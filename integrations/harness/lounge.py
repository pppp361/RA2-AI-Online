"""Local pre-game group chat. Model numbers identify invitations, not map seats."""

from contextlib import closing
from pathlib import Path
import sqlite3
import time

# The same release limit is embedded in the native Skirmish menu at build time.
MAX_MODELS = int(Path(__file__).with_name("model_limit.json").read_text("ascii").strip())
if not 1 <= MAX_MODELS < 30:
    raise ValueError("Invalid Harness release capacity. Reinstall the matching game and MCP files.")
NUMBERS = range(1, MAX_MODELS + 1)


def slot(work, number):
    if type(number) is not int or number not in NUMBERS:
        raise ValueError(f"Select model_no from 1 to {MAX_MODELS}")
    return work / "slots" / str(number)


def ready(work, number):
    try:
        return 0 <= time.time() - (slot(work, number) / "waiting.json").stat().st_mtime < 7
    except OSError:
        return False


def line(value, limit=16):
    value = value.strip()
    if (not value or len(value.encode("utf-16-le")) > 2 * limit
            or any(ord(c) < 32 or 127 <= ord(c) <= 159 for c in value)):
        raise ValueError(f"请输入一行文字，长度为 1 至 {limit} 个字符。")
    return value


def read_name(path):
    try:
        return line(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return ""


def write_name(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    if value:
        temp = path.with_suffix(".tmp")
        temp.write_text(value, encoding="utf-8")
        temp.replace(path)
    else:
        path.unlink(missing_ok=True)


def display(work, number):
    if number == 0:
        return "玩家"
    directory = slot(work, number)
    return (read_name(directory / "alias.txt") or (ready(work, number) and read_name(directory / "name.txt"))
            or f"大模型{number}")


def save_aliases(work, names):
    values = [line(v) if v.strip() else "" for v in names]
    effective = [v or (ready(work, n) and read_name(slot(work, n) / "name.txt")) or f"大模型{n}"
                 for n, v in zip(NUMBERS, values, strict=True)]
    if len({v.casefold() for v in effective + ["玩家"]}) != len(effective) + 1:
        raise ValueError("请为参战者选择不同的代号。")
    for n, alias in zip(NUMBERS, values):
        write_name(slot(work, n) / "alias.txt", alias)


def database(work: Path):
    db = sqlite3.connect(work / "lobby.sqlite3", timeout=2)
    db.execute("CREATE TABLE IF NOT EXISTS chat(id INTEGER PRIMARY KEY AUTOINCREMENT, "
               "number INTEGER, name TEXT, body TEXT)")
    return db


def latest(db):
    return db.execute("SELECT COALESCE(MAX(id),0) FROM chat").fetchone()[0]


def send(work, number, text, *, departure=False):
    name = display(work, number)
    text = line(text, 111)
    with closing(database(work)) as db, db:
        # Only positive slots represent model senders. A negative slot is a
        # listener withdrawing its invitation, never a participant's text.
        cursor = db.execute("INSERT INTO chat(number,name,body) VALUES(?,?,?)",
                            (-number if departure else number, name, text))
        db.execute("DELETE FROM chat WHERE id <= ?", (cursor.lastrowid - 256,))
        return cursor.lastrowid


def receive(db, after, exclude=None):
    messages = []
    for after, number, name, text in db.execute(
            "SELECT id,number,name,body FROM chat WHERE id>? ORDER BY id", (after,)):
        if abs(number) != exclude:
            messages.append({"kind": "player_left" if number < 0 else "chat",
                             "channel": "lobby", "sender": name, "model_no": abs(number),
                             "text": text, "lobby_id": after})
    return after, messages
