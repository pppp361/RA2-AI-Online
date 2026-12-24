"""Run the local lobby for the desktop game, or wait for its player's Start click."""

import json
import os
from pathlib import Path
import secrets
import sqlite3
import socket
import subprocess
import sys
import threading
import time
from contextlib import closing, contextmanager, ExitStack
from typing import Callable

if __package__:
    from . import lounge, atlas, game_data
else:
    import lounge, atlas, game_data

ROOT, PACKAGED = game_data.ROOT, game_data.PACKAGED
WORK, GAME = game_data.WORK, game_data.GAME
HIDDEN = getattr(subprocess, "CREATE_NO_WINDOW", 0)
LOCAL = ("127.0.0.1", 0)


def retail_dir() -> Path:
    if PACKAGED:
        return game_data.current(WORK)
    if override := os.environ.get("RA2_DIR"):
        path = Path(override)
    else:
        import tomllib
        with (ROOT / "config.toml").open("rb") as config:
            path = ROOT / tomllib.load(config)["paths"]["ra2_dir"]
    if not path.is_dir():
        raise FileNotFoundError(f"Set RA2_DIR to the retail game folder. Missing {path}")
    return path.resolve()


def configure(directory: Path) -> dict:
    if not GAME.is_file():
        raise FileNotFoundError(f"找不到游戏程序 {GAME}，请检查是否已完整解压。")
    retail = retail_dir()
    directory.mkdir(parents=True, exist_ok=True)
    config = '[paths]\nra2_dir = ' + json.dumps(retail.as_posix(), ensure_ascii=False)
    config += '\nsettings_dir = "."\n'
    (directory / "config.toml").write_text(config, encoding="utf-8")
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("VERA20K_")}
    env.pop("RA2_QUICKPLAY", None)
    env["RA2_DIR"] = str(retail)
    return env


@contextmanager
def exclusive(name):
    # The OS releases this lock even when a harness or GUI crashes.
    (WORK / name).parent.mkdir(parents=True, exist_ok=True)
    with (WORK / name).open("a+b") as lock:
        lock.seek(0)
        try:
            if os.name == "nt":
                import msvcrt
                msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as exc:
            raise RuntimeError(f"Another local player already holds {name}") from exc
        yield


@contextmanager
def register(model_no):
    with ExitStack() as stack:
        for number in lounge.NUMBERS if model_no is None else (model_no,):
            try:
                stack.enter_context(exclusive(lounge.slot(WORK, number) / "model.lock"))
            except RuntimeError:
                continue
            yield number
            return
    raise RuntimeError(f"Requested model number is busy. Use a free number (1–{lounge.MAX_MODELS}) or wait for a vacancy.")


def watch_lobby(stop, first_message):
    """Bridge the native page to the same SQLite inbox as the model listeners."""
    cursor = first_message
    history = []
    aliases = [lounge.read_name(lounge.slot(WORK, n) / "alias.txt") for n in lounge.NUMBERS]
    last = None
    with closing(lounge.database(WORK)) as db:
        while not stop.is_set():
            try:
                for path in sorted(WORK.glob("post-*.json")):
                    try:
                        if path.stat().st_size > 4096:
                            raise ValueError("输入过长")
                        post = json.loads(path.read_bytes())
                        number = post.get("alias")
                        if number is None:
                            lounge.send(WORK, 0, post["text"])
                        else:
                            lounge.slot(WORK, number)
                            values = aliases.copy()
                            values[number-1] = post["text"]
                            lounge.save_aliases(WORK, values)
                            aliases = values
                            history.append(f"已设置模型 {number} 的代号为 {lounge.display(WORK, number)}")
                    except (ValueError, KeyError, TypeError, AttributeError) as error:
                        history.append(f"未发送  {error}")
                    path.unlink(missing_ok=True)
                cursor, messages = lounge.receive(db, cursor)
                for message in messages:
                    history.append(f"{message['sender']}  {message['text']}")
                history = history[-64:]
                if history != last:
                    temp = WORK / "chat.tmp"
                    temp.write_text(json.dumps(history, ensure_ascii=False), encoding="utf-8")
                    temp.replace(WORK / "chat.json")
                    last = history.copy()
            except (OSError, sqlite3.Error) as error:
                print(f"Lobby update failed: {error}", file=sys.stderr)
            stop.wait(0.15)


@contextmanager
def human_session():
    """One lobby for the lifetime of the human game window."""
    with exclusive("human.lock"):
        human = WORK / "human"
        if PACKAGED:
            game_data.setup(ROOT, WORK, GAME)
        env = configure(human)
        env["VERA20K_HARNESS_LOBBY"] = str(WORK)
        # This file belongs to the one human window protected by human.lock.
        active = human / "active.txt"
        active.unlink(missing_ok=True)
        env["VERA20K_HARNESS_TRANSCRIPT"] = str(human / "chat.jsonl")
        # Requests left by an interrupted room can include private team plans.
        # Never broadcast those to a new room or silently discard them.
        if pending := list(WORK.glob("post-*.json")):
            archive = WORK / "unsent" / str(time.time_ns())
            archive.mkdir(parents=True)
            for path in pending:
                path.rename(archive / path.name)
        for path in (WORK / "selection.json", WORK / "chat.json"):
            path.unlink(missing_ok=True)
        with closing(lounge.database(WORK)) as db:
            start = lounge.latest(db)
        stop = threading.Event()
        watcher = threading.Thread(target=watch_lobby, args=(stop, start), daemon=True)
        watcher.start()
        try:
            yield human, env
        finally:
            (WORK / "selection.json").unlink(missing_ok=True)
            stop.set()
            watcher.join(timeout=6)
            if active.is_file():
                for ticket in active.read_text(encoding="ascii").splitlines():
                    if len(ticket) == 32 and all(c in "0123456789abcdef" for c in ticket):
                        (WORK / "matches" / ticket / "agent" / "human.closed").touch()
                active.unlink(missing_ok=True)


def play() -> int:
    """Development entry when running the lobby from source."""
    with human_session() as (human, env), (human / "human.log").open("wb") as log:
        return subprocess.run([GAME, "-WIN"], cwd=human, env=env,
                              stdin=subprocess.DEVNULL, stdout=log,
                              stderr=subprocess.STDOUT, creationflags=HIDDEN).returncode


def serve_desktop(read, output):
    """The installed EXE already owns the GUI. Pipe EOF covers game exit and a crash."""
    with human_session() as (human, env):
        print(json.dumps({"lobby": env["VERA20K_HARNESS_LOBBY"], "retail": env["RA2_DIR"],
                          "human": str(human), "transcript": env["VERA20K_HARNESS_TRANSCRIPT"]}),
              file=output, flush=True)
        read(1)


def public_settings(agent: Path, port: int) -> dict:
    # The native client deserializes the actual launch. Don't forward the
    # roster, paths, fogged locations or other private settings to MCP.
    path = agent / "launch.json"
    if path.stat().st_size > 1024 * 1024:
        raise ValueError("Invalid launch size")
    packet = json.loads(path.read_bytes())
    if not isinstance(packet, dict):
        raise ValueError("Invalid invitation")
    ports, source = packet.get("ports"), packet.get("source")
    if (not isinstance(ports, list) or not 2 <= len(ports) <= lounge.MAX_MODELS + 1 or type(source) is not int
            or not 0 < source < len(ports) or ports[source] != port):
        raise ValueError("Guest port differs from this registration")
    limits = {"max_orders": (1, 32), "cooldown_ticks": (0, 150),
              "seat": (2, 30), "seed": (0, 2**32 - 1)}
    for key, (low, high) in limits.items():
        n = packet.get(key)
        if type(n) is not int or not low <= n <= high:
            raise ValueError(f"Invalid human setting {key}")
    if not isinstance(packet.get("map"), str) or not 1 <= len(packet["map"]) <= 512:
        raise ValueError("Missing map name")
    if type(packet.get("full_map", False)) is not bool:
        raise ValueError("Invalid human setting full_map")
    public = {k: packet[k] for k in ("map", "seed", "seat", "max_orders", "cooldown_ticks")}
    if packet.get("static_sha256"):
        public["_selection"] = atlas.Selection(packet["static_sha256"].lower(), packet["map"], agent / "spawnmap.ini")
    return {**public, "full_map": packet.get("full_map", False)}


def wait_for_human(
    cancel: threading.Event, on_launch: Callable[[dict], None], registered: threading.Event,
    *, model_no=None, display_name=None, on_lobby=None,
) -> subprocess.Popen[bytes] | None:
    """Register one waiting seat. Only the GUI can submit its committed launch."""
    with register(model_no) as number, closing(lounge.database(WORK)) as db, socket.socket() as listener, socket.socket(
        socket.AF_INET, socket.SOCK_DGRAM
    ) as port:
        ticket = secrets.token_hex(16)
        agent = WORK / "matches" / ticket / "agent"
        # A seat can join even before the host has selected the game data.
        agent.mkdir(parents=True, exist_ok=True)
        port.bind(LOCAL)
        listener.bind(LOCAL)
        listener.listen(1)
        listener.settimeout(0.2)
        offer = {"ticket": ticket, "port": listener.getsockname()[1], "agent_port": port.getsockname()[1]}
        directory = lounge.slot(WORK, number)
        lounge.write_name(directory / "name.txt", lounge.line(display_name) if display_name else f"大模型{number}")
        waiting = directory / "waiting.json"
        cursor = lounge.latest(db)

        def poll_chat():
            nonlocal cursor
            if on_lobby:
                cursor, messages = lounge.receive(db, cursor, exclude=number)
                on_lobby(number, lounge.display(WORK, number), messages)

        temp = agent / "offer.tmp"
        temp.write_text(json.dumps(offer), encoding="ascii")
        temp.replace(waiting)
        try:
            poll_chat()
            registered.set()
            heartbeat = time.monotonic()
            while not cancel.is_set():
                poll_chat()
                if time.monotonic() - heartbeat >= 2:
                    # Only a live listener advertises readiness on the native page.
                    os.utime(waiting)
                    heartbeat = time.monotonic()
                try:
                    conn, _ = listener.accept()
                except TimeoutError:
                    continue
                with conn:
                    conn.settimeout(0.5)
                    try:
                        with conn.makefile("rb") as line:
                            if line.readline(64) != f"PREPARE {ticket}\n".encode("ascii") or cancel.is_set():
                                continue
                            settings = public_settings(agent, offer["agent_port"])
                            conn.sendall(f"READY {ticket}\n".encode("ascii"))
                            conn.settimeout(12)
                            requested = line.readline(64)
                    except OSError:
                        continue
                    if requested != f"START {ticket}\n".encode("ascii") or cancel.is_set():
                        continue
                    poll_chat()
                    waiting.unlink(missing_ok=True)
                    port.close()
                    if cancel.is_set():
                        return None
                    env = configure(agent)
                    env["VERA20K_HARNESS_TRANSCRIPT"] = str(agent / "chat.jsonl")
                    on_launch(settings)
                    with (agent / "peer.log").open("wb") as log:
                        child = subprocess.Popen(
                            [GAME, "--harness-peer"], cwd=agent, env=env,
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            stderr=log, creationflags=HIDDEN,
                        )
                    try:
                        conn.sendall(f"OK {ticket}\n".encode("ascii"))
                    except OSError:
                        child.stdin.close()
                        child.stdout.close()
                        threading.Thread(target=child.wait, daemon=True).start()
                        raise
                    return child
        finally:
            if waiting.exists() and cancel.is_set():
                try:
                    lounge.send(WORK, number, "已退出大厅", departure=True)
                except (OSError, ValueError, sqlite3.Error):
                    pass
            waiting.unlink(missing_ok=True)
    return None


def mcp_stdio() -> tuple[str, list[str]]:
    """Return absolute stdio paths for Agent configuration and manual setup."""
    script = Path(__file__).resolve().with_name("server.py").as_posix()
    return Path(sys.executable).as_posix(), ["-B", "-X", "utf8", script]


if __name__ == "__main__":
    try:
        if sys.argv[1:] == ["--desktop-lobby"]:
            serve_desktop(sys.stdin.buffer.read, sys.stdout)
            sys.exit(0)
        if not PACKAGED and sys.argv[1:] == ["--play"]:
            sys.exit(play())
        raise RuntimeError("请从 RA2 AI Online.exe 打开游戏。")
    except (OSError, RuntimeError, KeyError, ValueError, sqlite3.Error) as error:
        if sys.argv[1:] == ["--desktop-lobby"]:
            print(json.dumps({"error": str(error)}), flush=True)
        print(error, file=sys.stderr)
        sys.exit(1)
