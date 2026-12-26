"""What is saved in a data folder, whoever has it open: the scripts' own reader. It copies the file first, since the engine holds a lock on it, and
lets build/rounds read the copy (`facts.py build store.rounds:rounds`)."""
import json, os, shutil, subprocess, tempfile
from pathlib import Path

ROUNDS = Path(__file__).resolve().parents[2] / "build/rounds"
# What an older Clawban had in files, by the key it is saved under now.
FORMER = {"workspace": "workspace.json", "settings": "settings.json", "seen": "journal/seen.json", "rust-outbox": "outbox.json", "restarts/threads": "session-restarts.json"}


def state(home, *keys):
    """The text of each value by its key, and "journal", the rows as JSON. From the former files as long as there is nothing else."""
    home = Path(home)
    if not (home / "clawban.bdb").exists():
        names = {**FORMER, **{key: key for key in keys}}
        return {key: (home / name).read_text() for key, name in names.items() if (home / name).exists()}
    with tempfile.TemporaryDirectory(prefix="clawban-state.") as top:
        there = Path(top).resolve() / "data"
        there.mkdir(mode=0o700)
        shutil.copy(home / "clawban.bdb", there)
        ran = subprocess.run([ROUNDS, "dump", *keys], env={**os.environ, "CLAWBAN_HOME": str(there)}, capture_output=True, text=True, timeout=60)
        assert ran.returncode == 0, ran.stderr
        return json.loads(ran.stdout)


def boards(home):
    return json.loads(state(home)["workspace"])


def as_written(text):
    """To compare two texts by all they say, each number as it was written."""
    return json.loads(text, parse_float=str, parse_int=str)
