"""One case of proof.sh. Each has engines, servers and a folder of its own, and fails by an assertion."""
import contextlib, ctypes, http.client, json, os, random, shutil, signal, socket, statistics, subprocess, sys, tempfile
import threading, time, uuid

HERE = os.path.dirname(os.path.abspath(__file__))
LIST, NOTE, WAIT = "clawban_list_boards", "clawban_add_note", "clawban_wait"
CARD = "CARD-0"


def say(text):
    print("  " + text, flush=True)


def until(what, check, seconds=10):
    end = time.monotonic() + seconds
    while not (found := check()):
        assert time.monotonic() < end, f"no {what} after {seconds} s"
        time.sleep(0.01)
    return found


def later(work):
    """Does it in a thread. The answer is a function that waits for what it returned."""
    done = []
    thread = threading.Thread(target=lambda: done.append(work()), daemon=True)
    thread.start()
    return lambda: (thread.join(20), done[0])[1]


class Clawban:
    """A folder of made-up boards with an engine on it. Whoever starts the engine starts it again: here, this script."""

    def __init__(self, cards):
        self.home, self.programs = os.path.realpath(tempfile.mkdtemp(prefix="eng")), HERE
        self.log = open(f"{self.home}/log", "a+")
        self.seed = {"schema": 3, "madeUp": {"kept": [1, 2]}, "boards": [{"id": f"BOARD-{b}", "name": n} for b, n in
                     enumerate(("Trailhead", "Chores"))], "cards": [{"id": f"CARD-{c}", "boardID": f"BOARD-{c % 2}",
                     "title": f"Made-up card {c}", "unknown": c, "notes": "First line"} for c in range(cards)]}
        with open(f"{self.home}/workspace.json", "w") as file:
            json.dump(self.seed, file)
        self.start()
        self.server()
        assert self.address()["port"] != 47821

    def start(self):
        env = {"CLAWBAN_HOME": self.home, "CLAWBAN_FAULTS": "1"}
        self.engine = subprocess.Popen([f"{self.programs}/clawban-engine"], env=env, stderr=self.log,
                                       stdin=subprocess.DEVNULL)

    def address(self):
        with contextlib.suppress(FileNotFoundError), open(f"{self.home}/mcp.json") as file:
            return json.load(file)

    def server(self, other_than=None):
        """The process of the server that answers now."""
        def answers():
            at = self.address()
            with contextlib.suppress(OSError, http.client.HTTPException):
                return at and at["pid"] != other_than and self.ask("GET", "/health")[0] == 200 and at["pid"]
        return until("server", answers)

    def connect(self):
        return http.client.HTTPConnection("127.0.0.1", (self.address() or {"port": 1})["port"], timeout=320)

    def ask(self, method, path, body=None, **headers):
        line = self.connect()
        try:
            line.request(method, path, body, {"Authorization": f"Bearer {(self.address() or {}).get('token')}", **headers})
            answer = line.getresponse()
            return answer.status, json.loads(answer.read())
        finally:
            line.close()

    def call(self, name, **arguments):
        status, said = self.ask("POST", "/call", json.dumps({"name": name, "arguments": arguments}))
        assert status == 200, said
        return said["content"][0]["text"], said["isError"]

    def waiting(self, seconds=300):
        """A slow call under way: its connection."""
        line = self.connect()
        body = json.dumps({"name": WAIT, "arguments": {"seconds": seconds}})
        line.request("POST", "/call", body, {"Authorization": f"Bearer {self.address()['token']}"})
        return line

    def links(self):
        """How many connections the engine has: one from the server, and one for each call under way."""
        found = subprocess.run(["lsof", "-a", "-U", "-p", str(self.engine.pid)], capture_output=True, text=True).stdout
        return found.count("engine.sock") - 1

    def fault(self, name):
        open(f"{self.home}/trap-{name}", "w").close()

    def notes(self):
        """The lines of the card, once the whole file was found to be as it should."""
        with open(f"{self.home}/workspace.json") as file:
            now = json.load(file)
        now.pop("changes", None)
        lines = now["cards"][0]["notes"].split("\n")
        now["cards"][0]["notes"] = "First line"
        assert now == self.seed, "something else changed"
        return lines

    def kill_server(self):
        """The child first, while the engine can't start another. A number in an old file may be another program's by now."""
        self.engine.send_signal(signal.SIGSTOP)
        pid = (self.address() or {"pid": 0})["pid"]
        runs = subprocess.run(["ps", "-o", "command=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
        if runs == f"{self.programs}/clawban-mcp-server":
            os.kill(pid, signal.SIGKILL)
        self.engine.send_signal(signal.SIGCONT)

    def end(self):
        """There is no other way to end than this: both are made to be killed."""
        self.kill_server()
        self.engine.kill()
        self.engine.wait()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.end()
        shutil.rmtree(self.home)


def right(app):
    "Who may connect"
    body = json.dumps({"name": LIST})
    for what, wanted, headers in (("the token", 200, {}), ("no token", 401, {"Authorization": ""}),
                                  ("a wrong token", 401, {"Authorization": "Bearer " + "0" * 64}),
                                  ("a web page's Origin", 403, {"Origin": "http://127.0.0.1"}),
                                  ("another Host", 403, {"Host": "example.com"})):
        status = app.ask("POST", "/call", body, **headers)[0]
        assert status == wanted, (what, status)
        say(f"HTTP with {what}: {status}")
    first = app.address()["pid"]
    env = {"CLAWBAN_HOME": app.home}
    second = subprocess.run([f"{HERE}/clawban-engine"], env=env, capture_output=True, text=True, timeout=5)
    assert second.returncode == 1 and "another engine" in second.stderr
    say("a second engine: " + second.stderr.strip())
    assert subprocess.run([f"{HERE}/clawban-mcp-server"], env=env, timeout=5).returncode == 0
    assert app.address()["pid"] == first and app.server() == first
    say("a second server: turned away by the engine, and the first one's mcp.json stays")
    os.chmod(app.home, 0o755)
    second = subprocess.run([f"{HERE}/clawban-engine"], env=env, capture_output=True, text=True, timeout=5)
    assert "0700" in second.stderr
    say("a folder others can read: " + second.stderr.strip())
    # macOS keeps this one for root, with mode 0700.
    second = subprocess.run([f"{HERE}/clawban-engine"], env={"CLAWBAN_HOME": "/private/var/audit"}, capture_output=True,
                            text=True, timeout=5)
    assert "another account's" in second.stderr
    say("a folder of another account: " + second.stderr.strip())


def times(work, count=20):
    """How long it takes, `count` times, in milliseconds."""
    out = []
    for _ in range(count):
        start = time.perf_counter()
        work()
        out.append((time.perf_counter() - start) * 1000)
    return out


def told(ms):
    return f"middle {statistics.median(ms):.2f} ms, slowest {max(ms):.2f} ms"


def quick(app):
    "Quick calls while slow ones wait, and cancelling"
    def boards():
        assert "2 board(s)" in app.call(LIST)[0]
    times(boards)
    alone, beside = [], []
    for _ in range(5):
        alone += times(boards)
        slow = [app.waiting() for _ in range(3)]
        until("three waiting calls", lambda: app.links() == 4)
        beside += times(boards)
        assert app.links() == 4
        slow[0].close()
        until("cancelled call", lambda: app.links() == 3)
        for line in slow:
            line.close()
        until("cancelled calls", lambda: app.links() == 1)
    say(f"5 times 20 quick calls, nothing else:           {told(alone)}")
    say(f"5 times 20 quick calls, three slow ones wait:   {told(beside)}")
    assert statistics.median(beside) < statistics.median(alone) * 1.5 + 0.2
    say("closing one slow call ends it in the engine too, and the other two still wait")


def session(app):
    "Two agents through the bridge, and a real trap of the server in the middle"
    first = app.server()
    ann, bob = Bridge(app, "agent A"), Bridge(app, "agent B")
    ann.ask(WAIT)
    until("waiting call", lambda: app.links() == 2)
    assert "2 board(s)" in bob.ask(LIST).hear()
    say("        . the server is told to trap when a change is saved and not yet answered")
    app.fault("server-before-answer")
    assert "Lost" in bob.ask(NOTE, card=CARD, note="Buy a map", change_id="b-1").hear() and "Lost" in ann.hear()
    start = time.monotonic()
    app.server(other_than=first)
    say(f"        . another server is there {time.monotonic() - start:.2f} s later")
    assert "not again" in bob.ask(NOTE, card=CARD, note="Buy a map", change_id="b-1").hear()
    assert app.notes() == ["First line", "Buy a map"]
    say(f"        . the card's notes: {app.notes()}")
    app.log.seek(0)
    say("        . the first server's last words: " + app.log.read().split(" index ")[-1].split("\n")[0])


def traps(app):
    "A real trap of the engine during a change"
    server = app.server()
    for number, (moment, wanted) in enumerate((("before-save", "Added (change_id"), ("after-save", "not again")), 1):
        slow = app.waiting(1)
        until("waiting call", lambda: app.links() == 2)
        app.fault("engine-" + moment)
        # No change_id: the server gives it one, and that is enough here.
        said = later(lambda: app.call(NOTE, card=CARD, note=f"note {number}"))
        code = app.engine.wait(5)
        app.start()
        text, is_error = said()
        assert not is_error and wanted in text and app.notes()[number:] == [f"note {number}"], text
        assert b"Waited." in slow.getresponse().read() and app.server() == server
        say(f"it traps {moment.replace('-', ' the ')} (exit code {code}) and is started again: the same call is answered "
            f"\"{text.split(' (')[0]}\", and the note is there once. The server and a waiting call live on")


def hello(app):
    "A server that is gone before the engine reads its first words"
    app.end()
    os.remove(f"{app.home}/mcp.json")
    # This engine finds no program to start, so this script is the only server.
    app.programs = app.home
    shutil.copy(f"{HERE}/clawban-engine", app.home)
    app.start()

    def connected():
        line = socket.socket(socket.AF_UNIX)
        with contextlib.suppress(OSError):
            line.connect(f"{app.home}/engine.sock")
            return line
        line.close()

    line = until("engine", connected)
    until("connection", lambda: app.links() == 1)
    app.engine.send_signal(signal.SIGSTOP)
    line.sendall(b'{"do":"serve"}\n')
    line.close()
    app.engine.send_signal(signal.SIGCONT)
    until("end of the connection", lambda: app.links() == 0)
    shutil.copy(f"{HERE}/clawban-mcp-server", app.home)
    app.server()
    assert "2 board(s)" in app.call(LIST)[0]
    say("the engine notices, and starts a server as soon as it can")


def alone(app):
    "No engine comes back, or each one ends on the same call"
    server = app.server()
    app.engine.kill()
    app.engine.wait()
    start = time.monotonic()
    text, is_error = app.call(LIST)
    assert is_error and 4.5 < time.monotonic() - start < 6
    say(f"without an engine, after {time.monotonic() - start:.1f} s: {text}")
    until("end of the server", lambda: subprocess.run(["ps", "-p", str(server)], capture_output=True).returncode)
    say(f"the server ends by itself {time.monotonic() - start:.1f} s after its engine")
    app.start()
    app.server(other_than=server)
    app.fault("engine-before-save")
    said = later(lambda: app.call(NOTE, card=CARD, note="bad", change_id="bad-one"))
    app.engine.wait(5)
    app.fault("engine-before-save")
    app.start()
    app.engine.wait(5)
    text, is_error = said()
    assert is_error and app.notes() == ["First line"]
    say(f"a call that ends two engines isn't tried on a third: {text}")


def kills(app):
    "Killed at random moments while three agents add notes"
    acked, again, asked, stop = set(), [], [0], threading.Event()

    def agent(name):
        while not stop.is_set():
            note = change = f"{name}-{uuid.uuid4()}"
            while True:
                asked[0] += 1
                try:
                    text, is_error = app.call(NOTE, card=CARD, note=note, change_id=change)
                except (OSError, http.client.HTTPException, ValueError):
                    time.sleep(0.02)
                    continue
                if not is_error:
                    break
                assert "may have been" in text or "wasn't added" in text, text
            again.extend(["not again"] * ("not again" in text))
            acked.add(note)

    def check():
        known = set(acked)
        lines = app.notes()[1:]
        assert len(lines) == len(set(lines)), "a note is there twice"
        assert known <= set(lines), f"lost: {known - set(lines)}"

    agents = [later(lambda name=name: agent(name)) for name in ("a", "b", "c")]
    halves, victims = 0, {"engine": 0, "server": 0, "both": 0}
    for n in range(40):
        before = len(acked)
        until("progress", lambda: len(acked) > before + 2)
        app.server()
        time.sleep(random.random() / 4)
        victim = ("engine", "server", "engine", "both")[n % 4]
        victims[victim] += 1
        if victim != "engine":
            app.kill_server()
        if victim != "server":
            app.engine.kill()
        if victim != "server":
            app.engine.wait()
            halves += any(".blood-tmp-" in name for name in os.listdir(app.home))
            check()
            app.start()
        check()
    stop.set()
    for finished in agents:
        finished()
    assert set(app.notes()[1:]) == acked and halves and again
    say(f"40 kills ({', '.join(f'{k} {v}' for k, v in victims.items())}): {len(acked)} notes, each there once, "
        f"and the rest of the file as it was, after every kill")
    say(f"{asked[0]} calls; {halves} kills left an unfinished file; {len(again)} retries of saved notes were recognised")


def usage(pid):
    """CPU seconds, wake-ups and the memory footprint in MB, from the system."""
    room = (ctypes.c_uint64 * 64)()
    assert ctypes.CDLL("/usr/lib/libproc.dylib").proc_pid_rusage(pid, 2, room) == 0
    ticks = int(subprocess.run(["sysctl", "-n", "hw.tbfrequency"], capture_output=True).stdout)
    return (room[2] + room[3]) / ticks, room[4] + room[5], room[9] / 2**20


def extra(app):
    "The time of the extra step, and of a change"
    health, boards = [], []
    for _ in range(300):
        health += times(lambda: app.ask("GET", "/health"), 1)
        boards += times(lambda: app.call(LIST), 1)
    say(f"a call the server answers itself:  {told(health)}")
    say(f"the boards, from the engine:       {told(boards)}")
    say(f"so the extra step takes about {statistics.median(boards) - statistics.median(health):.2f} ms")
    say(f"a change, which waits for the disk: {told(times(lambda: app.call(NOTE, card=CARD, note='x'), 50))}")


def idle(app):
    "Memory and idle CPU"
    pids = {"engine": app.engine.pid, "server": app.server()}
    app.slow = [app.waiting() for _ in range(3)]
    until("waiting calls", lambda: app.links() == 4)
    fresh = {name: usage(pid) for name, pid in pids.items()}
    times(lambda: app.call(LIST), 1000)
    busy = {name: usage(pid) for name, pid in pids.items()}
    time.sleep(20)
    for name, pid in pids.items():
        cpu, wakes, size = usage(pid)
        say(f"{name}: {fresh[name][2]:.1f} MB at the start, {size:.1f} MB after 1,000 calls, which took "
            f"{(busy[name][0] - fresh[name][0]) * 1000:.0f} ms of CPU; idle for 20 s, three calls waiting: "
            f"{(cpu - busy[name][0]) * 1000:.2f} ms of CPU, {wakes - busy[name][1]} wake-ups")


class Bridge:
    """The MCP trial's stdio bridge, as an agent starts it."""

    def __init__(self, app, name):
        self.name = name
        self.process = subprocess.Popen([f"{HERE}/bridge"], env={"CLAWBAN_HOME": app.home}, stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, text=True)

    def ask(self, tool, **arguments):
        asked = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": arguments}}
        say(f"{self.name} > {tool} {json.dumps(arguments)}")
        print(json.dumps(asked), file=self.process.stdin, flush=True)
        return self

    def hear(self):
        text = json.loads(self.process.stdout.readline())["result"]["content"][0]["text"]
        say(f"{self.name} < " + text.replace("\n", "\n" + " " * 12))
        return text


CASES = {quick: 200, extra: 200, right: 4, session: 4, traps: 200, hello: 4, alone: 4, kills: 3000, idle: 200}
if __name__ == "__main__":
    for case, cards in CASES.items():
        if case.__name__ == sys.argv[1]:
            print(f"{case.__name__}: {case.__doc__}")
            with Clawban(cards) as made_up:
                case(made_up)
