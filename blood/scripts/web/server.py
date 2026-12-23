#!/usr/bin/python3
"""The server the tests of `web` talk to: HTTPS, plain HTTP and WebSockets on this Mac, with certificates made for this run.

server.blood starts it. It prints one line of JSON when it is ready and stops when its standard input closes, so it can't
outlive a test. The keys are in a temporary folder that is gone before the first request.
"""

import base64
import hashlib
import json
import os
import shutil
import socket
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

OPENSSL = "/usr/bin/openssl"
LEAF = """basicConstraints=critical,CA:FALSE
keyUsage=critical,digitalSignature
extendedKeyUsage=serverAuth
subjectAltName={names}
"""
CONFIG = """[ca]
default_ca=d
[d]
new_certs_dir={dir}
database={dir}/{ca}.index
serial={dir}/{ca}.serial
default_md=sha256
policy=p
unique_subject=no
[p]
commonName=supplied
[req]
distinguished_name=n
[n]
[v3_ca]
basicConstraints=critical,CA:TRUE
keyUsage=critical,keyCertSign,cRLSign
subjectKeyIdentifier=hash
"""


class Certificates:
    def __init__(self, folder):
        self.dir = folder

    def path(self, name):
        return os.path.join(self.dir, name)

    def write(self, name, text):
        with open(self.path(name), "w") as file:
            file.write(text)
        return self.path(name)

    def openssl(self, *args):
        done = subprocess.run([OPENSSL, *args], cwd=self.dir, capture_output=True, text=True, env={})
        if done.returncode:
            sys.exit(f"openssl {args[0]} failed: {done.stderr}")

    def key(self, name):
        self.openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", name + ".key")

    def authority(self, ca):
        self.write(ca + ".cnf", CONFIG.format(dir=self.dir, ca=ca))
        self.write(ca + ".index", "")
        self.write(ca + ".serial", "1000")
        self.key(ca)
        self.openssl("req", "-x509", "-new", "-key", ca + ".key", "-sha256", "-days", "2", "-subj",
                     f"/CN=Throwaway {ca}", "-config", ca + ".cnf", "-extensions", "v3_ca", "-out", ca + ".pem")

    def leaf(self, name, ca, names, start, end):
        """A server context for a certificate good from `start` to `end`, in seconds from now."""
        self.key(name)
        self.openssl("req", "-new", "-key", name + ".key", "-subj", "/CN=test", "-config", ca + ".cnf", "-out",
                     name + ".csr")
        self.write(name + ".ext", LEAF.format(names=names))
        when = [time.strftime("%y%m%d%H%M%SZ", time.gmtime(time.time() + t)) for t in (start, end)]
        self.openssl("ca", "-batch", "-notext", "-config", ca + ".cnf", "-cert", ca + ".pem", "-keyfile", ca + ".key",
                     "-extfile", name + ".ext", "-startdate", when[0], "-enddate", when[1], "-in", name + ".csr", "-out",
                     name + ".pem")
        with open(self.path(name + ".pem")) as leaf, open(self.path(ca + ".pem")) as root:
            chain = self.write(name + ".chain", leaf.read() + root.read())
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(chain, self.path(name + ".key"))
        return context

    def fingerprint(self, ca):
        with open(self.path(ca + ".pem")) as file:
            return hashlib.sha256(ssl.PEM_cert_to_DER_cert(file.read())).hexdigest()


class Notes:
    """What the server has seen, for tests to ask about."""

    def __init__(self):
        self.changed = threading.Condition()
        self.requests = []

    def add(self, key, **note):
        with self.changed:
            self.requests.append((key, note))
            self.changed.notify_all()

    def about(self, key, wait):
        """The notes under `key`, once there is one; none after `wait` seconds."""
        with self.changed:
            self.changed.wait_for(lambda: any(k == key for k, _ in self.requests), wait)
            return [note for k, note in self.requests if k == key]


NOTES = Notes()


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def setup(self):
        if isinstance(self.request, ssl.SSLSocket):
            self.request.settimeout(20)
            self.request.do_handshake()
        self.request.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        super().setup()

    def do_POST(self):
        self.answer(self.rfile.read(int(self.headers.get("Content-Length", 0))))

    def do_GET(self):
        self.answer(None)

    def answer(self, body):
        url = urlsplit(self.path)
        self.q = {k: v[0] for k, v in parse_qs(url.query).items()}
        self.key = self.q.get("key", "")
        NOTES.add(self.key, path=url.path, method=self.command, authorization=self.headers.get("Authorization"),
                  other=self.headers.get("X-Other"), body=len(body or b""))
        route = getattr(self, "on_" + url.path.strip("/").replace("-", "_"), None)
        if route is None:
            return self.reply(404, {"error": "no such page"})
        try:
            route(body)
        except (OSError, ssl.SSLError):
            self.close_connection = True
            NOTES.add(self.key + ":gone", path="gone")

    def reply(self, status, value, headers=()):
        data = value if isinstance(value, bytes) else json.dumps(value).encode()
        self.send_response(status)
        if not any(name == "Content-Type" for name, _ in headers):
            self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        for name, value in headers:
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(data)

    def chunk(self, data):
        self.wfile.write(b"%x\r\n%s\r\n" % (len(data), data))
        self.wfile.flush()

    def start_chunks(self):
        self.send_response(200)
        self.send_header("Content-Type", self.q.get("type", "text/event-stream"))
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()

    def vanish(self):
        """Hangs up without a goodbye."""
        self.close_connection = True
        self.wfile.flush()
        self.connection.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
        os.close(self.connection.detach())

    def wait_for_hangup(self):
        self.request.settimeout(20)
        self.rfile.read(1)
        self.close_connection = True
        NOTES.add(self.key + ":gone", path="gone")

    # Pages

    def on_echo(self, body):
        self.reply(200, {"method": self.command, "headers": {k.lower(): v for k, v in self.headers.items()},
                         "body": (body or b"").decode()})

    def on_json(self, _):
        self.reply(200, {"title": "A made-up card", "count": 3}, [("X-Reply", "Yes")])

    def on_error(self, _):
        self.reply(int(self.q.get("status", 500)), {"error": "made-up failure"})

    def on_stream(self, _):
        """`n` pieces (0 is no end), one every `ms`."""
        n, gap = int(self.q["n"]), int(self.q["ms"]) / 1000
        self.start_chunks()
        i = 0
        while n == 0 or i < n:
            self.chunk(b"piece %d\n" % i)
            i += 1
            time.sleep(gap)
        self.chunk(b"")

    def on_big(self, _):
        """`bytes` bytes, announced with a length or not."""
        left = int(self.q["bytes"])
        if self.q.get("length") == "1":
            self.send_response(200)
            self.send_header("Content-Length", str(left))
            self.end_headers()
            send = self.wfile.write
        else:
            self.start_chunks()
            send = self.chunk
        block = b"x" * 65536
        while left:
            send(block[:min(left, len(block))])
            left -= min(left, len(block))
        if self.q.get("length") != "1":
            self.chunk(b"")

    def on_silent(self, _):
        self.wait_for_hangup()

    def on_hangup(self, _):
        self.vanish()

    def on_cut(self, _):
        self.send_response(200)
        self.send_header("Content-Length", "100")
        self.end_headers()
        self.wfile.write(b"only this")
        self.vanish()

    def on_redirect(self, _):
        self.reply(int(self.q.get("code", 302)), {"moved": True}, [("Location", self.q["to"])])

    def on_loop(self, _):
        self.reply(302, {}, [("Location", "/loop?key=" + self.key)])

    def on_picture(self, _):
        self.reply(200, b"PNG made up", [("Content-Type", "Image/PNG")])

    def on_log(self, _):
        self.reply(200, NOTES.about(self.q.get("about", ""), int(self.q.get("wait", 0))))

    # WebSocket

    def on_ws(self, _):
        if "token" in self.q and self.headers.get("Authorization") != "Bearer " + self.q["token"]:
            return self.reply(401, {"error": "no"})
        accept = base64.b64encode(hashlib.sha1(
            (self.headers["Sec-WebSocket-Key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
        self.send_response(101)
        for name, value in (("Upgrade", "websocket"), ("Connection", "Upgrade"), ("Sec-WebSocket-Accept", accept)):
            self.send_header(name, value)
        self.end_headers()
        self.close_connection = True
        self.request.settimeout(20)
        while True:
            opcode, data = self.frame()
            if opcode == 8:
                NOTES.add(self.key + ":gone", path="gone")
                return self.send_frame(8, data)
            if data == b"drop":
                return self.vanish()
            elif data == b"bye":
                self.send_frame(8, struct.pack("!H", 1001))
            elif data in (b"last words", b"last words, then the end"):
                words, end = b"\x81\x03one\x81\x03two", b"\x88\x02" + struct.pack("!H", 1001)
                # Together, the client answers the end unasked. When the end comes later, only once its reader wants more.
                if data == b"last words":
                    self.wfile.write(words + end)
                else:
                    self.wfile.write(words)
                    time.sleep(0.05)
                    self.wfile.write(end)
                NOTES.add(self.key + ":said", path="said")
            elif data.startswith(b"send "):
                self.send_frame(1, b"y" * int(data[5:]))
            elif data == b"binary":
                self.send_frame(2, b"{}")
            elif data == b"three":
                for n in b"123":
                    self.send_frame(1, bytes([n]))
            else:
                self.send_frame(opcode, data)

    def exactly(self, n):
        data = self.rfile.read(n)
        if len(data) < n:
            raise OSError("gone")
        return data

    def frame(self):
        head, length = self.exactly(2)
        length &= 127
        if length == 126:
            length = struct.unpack("!H", self.exactly(2))[0]
        elif length == 127:
            length = struct.unpack("!Q", self.exactly(8))[0]
        mask = self.exactly(4)
        return head & 15, bytes(b ^ mask[i % 4] for i, b in enumerate(self.exactly(length)))

    def send_frame(self, opcode, data):
        n = len(data)
        size = bytes([n]) if n < 126 else b"\x7e" + struct.pack("!H", n) if n < 65536 else b"\x7f" + struct.pack("!Q", n)
        self.wfile.write(bytes([0x80 | opcode]) + size + data)
        self.wfile.flush()


class Server(ThreadingHTTPServer):
    daemon_threads = True
    request_queue_size = 128

    def __init__(self, context=None):
        super().__init__(("127.0.0.1", 0), Handler)
        self.context = context
        threading.Thread(target=self.serve_forever, daemon=True).start()

    def get_request(self):
        connection, address = super().get_request()
        if self.context:
            # The handshake happens on the connection's own thread.
            connection = self.context.wrap_socket(connection, server_side=True, do_handshake_on_connect=False)
        return connection, address

    def handle_error(self, request, client_address):
        pass


def closed_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def main():
    os.umask(0o077)
    folder = tempfile.mkdtemp(prefix="blood-web-")
    try:
        made = Certificates(folder)
        made.authority("known")
        made.authority("stranger")
        names, day = "DNS:localhost,DNS:pictures.example,IP:127.0.0.1", 24 * 60 * 60
        ready = {
            "good": Server(made.leaf("good", "known", names, -3600, day)),
            "expired": Server(made.leaf("expired", "known", names, -2 * day, -day)),
            "wrong_name": Server(made.leaf("wrong", "known", "DNS:other.example", -3600, day)),
            "stranger": Server(made.leaf("untrusted", "stranger", names, -3600, day)),
            "plain": Server(),
        }
        answer = {name: server.server_address[1] for name, server in ready.items()}
        answer.update(closed=closed_port(), ca=made.fingerprint("known"))
        # Loaded already: the keys needn't stay on disk while the tests run.
        shutil.rmtree(folder)
        print(json.dumps(answer), flush=True)
        sys.stdin.read()
    finally:
        shutil.rmtree(folder, ignore_errors=True)


main()
