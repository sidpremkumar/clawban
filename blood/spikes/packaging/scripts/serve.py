"""Serves a folder on a free port of 127.0.0.1 and prints the port. Under /slow/ it serves the same files, slowly."""
import http.server
import sys
import time


class Handler(http.server.SimpleHTTPRequestHandler):
    slow = False

    def translate_path(self, path):
        self.slow = path.startswith("/slow/")
        return super().translate_path(path.removeprefix("/slow"))

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def copyfile(self, source, outputfile):
        if not self.slow:
            return super().copyfile(source, outputfile)
        try:
            while chunk := source.read(16 * 1024):
                outputfile.write(chunk)
                time.sleep(0.1)
        except OSError:
            pass  # The app was quit during the download, which is what /slow/ is for.


server = http.server.ThreadingHTTPServer(
    ("127.0.0.1", 0), lambda *args: Handler(*args, directory=sys.argv[1])
)
print(server.server_port, flush=True)
server.serve_forever()
