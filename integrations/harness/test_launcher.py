"""Exercise the local invitation with temporary files and no game processes."""

import io
import json
from pathlib import Path
import socket
import tempfile
import threading
import tomllib
import unittest
from concurrent.futures import ThreadPoolExecutor
from unittest.mock import patch

if __package__:
    from . import launcher, server
else:
    import launcher
    import server


class TestLauncher(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.work = root / "work"
        self.game = root / "game"
        self.game.touch()
        self.enterContext(patch.multiple(launcher, WORK=self.work, GAME=self.game))
        self.enterContext(patch.object(launcher, "retail_dir", return_value=root / "零售数据"))
        self.spawn = self.enterContext(patch.object(launcher.subprocess, "Popen"))

    def test_play_opens_the_original_menu_without_a_scenario_or_guest(self):
        with patch.object(launcher.subprocess, "run") as run:
            run.return_value.returncode = 0
            self.assertEqual(launcher.play(), 0)
        self.assertEqual(run.call_args.args, ([self.game, "-WIN"],))
        human = self.work / "human"
        self.assertEqual(run.call_args.kwargs["cwd"], human)
        self.assertEqual(run.call_args.kwargs["env"]["VERA20K_HARNESS_LOBBY"], str(self.work))
        paths = tomllib.loads((human / "config.toml").read_text(encoding="utf-8"))["paths"]
        self.assertEqual(paths["settings_dir"], ".")
        self.assertEqual(Path(paths["ra2_dir"]).name, "零售数据")
        self.assertFalse((human / "spawn.ini").exists())
        self.spawn.assert_not_called()

    def test_portable_lobby_remembers_only_checked_game_data(self):
        root = self.game.parent / "游戏 目录"
        bad, good = root / "GameData", root / "原版"
        for folder in (bad, good):
            folder.mkdir(parents=True)
            (folder / "ra2md.mix").touch()
        data = launcher.game_data
        with patch.object(data, "candidates", return_value=[bad]), \
                patch.object(data, "choose_folder", return_value=good) as picker, \
                patch.object(data, "check", side_effect=["missing file", ""]):
            data.setup(root, self.work, self.game)
        self.assertIn("missing file", picker.call_args.args[0])
        self.assertEqual(data.current(self.work), good)
        self.assertFalse((root / "config.toml").exists())

    def test_early_join_does_not_request_game_files(self):
        cancel, ready = threading.Event(), threading.Event()
        with patch.object(launcher, "configure") as configure, ThreadPoolExecutor(1) as pool:
            task = pool.submit(launcher.wait_for_human, cancel, self.fail, ready)
            try:
                self.assertTrue(ready.wait(3))
                configure.assert_not_called()
            finally:
                cancel.set()
            self.assertIsNone(task.result(timeout=4))
        self.spawn.assert_not_called()

    def test_exe_owns_the_window_and_lobby_closes_on_eof(self):
        hello = io.StringIO()
        ticket = "e" * 32
        agent = self.work / "matches" / ticket / "agent"
        agent.mkdir(parents=True)

        def end_game(_):
            room = json.loads(hello.getvalue())
            self.assertEqual(Path(room["lobby"]), self.work)
            self.assertEqual(Path(room["retail"]).name, "零售数据")
            self.assertTrue((self.work / "human/config.toml").is_file())
            (self.work / "human/active.txt").write_text(ticket, encoding="ascii")
            (self.work / "selection.json").write_text("{}", encoding="utf8")
            return b""

        with patch.object(launcher.subprocess, "run") as run:
            launcher.serve_desktop(end_game, hello)
            run.assert_not_called()
        self.spawn.assert_not_called()
        self.assertTrue((agent / "human.closed").is_file())
        self.assertFalse((self.work / "selection.json").exists())
        with launcher.exclusive("human.lock"):
            pass

    def test_relaunch_keeps_unsent_requests_out_of_the_next_room(self):
        self.work.mkdir()
        stale = self.work / "post-0000000000000001.json"
        stale.write_text('{"alias":1,"text":"old"}', encoding="utf-8")
        with patch.object(launcher.subprocess, "run") as run:
            run.return_value.returncode = 0
            self.assertEqual(launcher.play(), 0)
        self.assertFalse(stale.exists())
        self.assertFalse((self.work / "slots/1/alias.txt").exists())
        kept, = (self.work / "unsent").glob(f"*/{stale.name}")
        self.assertEqual(json.loads(kept.read_bytes())["text"], "old")

    def test_only_a_matching_start_opens_the_selected_seat_once(self):
        cancel, registered = threading.Event(), threading.Event()
        public = {"map": "picked.map", "seat": 4, "max_orders": 3, "cooldown_ticks": 15,
                  "seed": 7, "full_map": True}
        seen = []
        waiting = self.work / "slots/1/waiting.json"
        with ThreadPoolExecutor(max_workers=1) as pool:
            future = pool.submit(launcher.wait_for_human, cancel, seen.append, registered)
            try:
                self.assertTrue(registered.wait(3))
                offer = json.loads(waiting.read_bytes())
                endpoint = ("127.0.0.1", offer["port"])
                ticket = offer["ticket"]
                agent = self.work / "matches" / ticket / "agent"
                packet = {**public, "session": {"private": True}, "source": 1, "ports": [123, offer["agent_port"]]}
                (agent / "launch.json").write_text(json.dumps(packet), encoding="ascii")
                with socket.create_connection(endpoint, timeout=3) as conn:
                    conn.sendall(b"START wrong-ticket\n")
                    self.assertEqual(conn.recv(1), b"")
                self.spawn.assert_not_called()
                self.assertEqual(seen, [])
                with socket.create_connection(endpoint, timeout=3) as conn:
                    conn.sendall(f"PREPARE {ticket}\n".encode("ascii"))
                    self.assertEqual(conn.recv(80), f"READY {ticket}\n".encode("ascii"))
                self.spawn.assert_not_called()
                with socket.create_connection(endpoint, timeout=3) as conn:
                    with conn.makefile("rb") as reply:
                        conn.sendall(f"PREPARE {ticket}\n".encode("ascii"))
                        self.assertEqual(reply.readline(), f"READY {ticket}\n".encode("ascii"))
                        conn.sendall(f"START {ticket}\n".encode("ascii"))
                        self.assertEqual(reply.readline(), f"OK {ticket}\n".encode("ascii"))
                self.assertIs(future.result(timeout=3), self.spawn.return_value)
            finally:
                cancel.set()
        self.assertEqual(seen, [public])
        self.spawn.assert_called_once()
        self.assertEqual(self.spawn.call_args.args, ([self.game, "--harness-peer"],))
        self.assertEqual(self.spawn.call_args.kwargs["cwd"], agent)
        self.assertNotIn("VERA20K_HARNESS_LOBBY", self.spawn.call_args.kwargs["env"])
        self.assertFalse(waiting.exists())

    def test_cancel_withdraws_the_invitation_without_starting_a_process(self):
        cancel, registered = threading.Event(), threading.Event()
        cancel.set()
        self.assertIsNone(launcher.wait_for_human(cancel, self.fail, registered))
        self.assertFalse((self.work / "slots/1/waiting.json").exists())
        self.spawn.assert_not_called()

    def test_listeners_chat_and_reuse_a_vacated_number_at_capacity(self):
        capacity = len(launcher.lounge.NUMBERS)
        self.assertGreaterEqual(capacity, 7)
        names = ["青龙", "朱雀"] + [f"队员{n}" for n in range(3, capacity + 1)]
        players = [server.Server() for _ in range(capacity)]
        spare = server.Server()
        try:
            for index, client in enumerate(players, 1):
                self.assertEqual(client.call("join_match", {})["model_no"], index)
            self.assertEqual(spare.call("join_match", {})["status"], "failed")
            launcher.lounge.save_aliases(self.work, names)
            launcher.lounge.send(self.work, 0, "准备好了吗？")
            for i, client in enumerate(players):
                match = client.match
                reply = match.deliver(match.wait_for_start(3))
                self.assertEqual(reply["display_name"], names[i])
                self.assertEqual([m["text"] for m in reply["messages"]], ["准备好了吗？"])
            first = players[0]
            with self.assertRaises(ValueError):
                first.call("send_chat", {"match_id": first.match.id, "channel": "team", "text": "拒绝"})
            first.call("send_chat", {"match_id": first.match.id, "channel": "lobby", "text": "是"})
            second = players[1].match
            self.assertEqual(second.deliver(second.wait_for_start(3))["messages"][0]["sender"], "青龙")
            self.assertNotIn("messages", first.match.status())
            second.close()
            self.assertTrue(second.exited.wait(3))
            self.assertTrue(spare.match.exited.wait(3))
            rejoined = spare.call("join_match", {"model_no": 2, "display_name": "Test"})
            self.assertEqual(rejoined["display_name"], "朱雀")
            self.assertNotIn("messages", rejoined)
        finally:
            for client in [*players, spare]:
                if client.match:
                    client.match.close()
                    self.assertTrue(client.match.exited.wait(4))
        self.spawn.assert_not_called()

    def test_high_registration_can_be_the_only_guest(self):
        game = server.Server()
        number = len(launcher.lounge.NUMBERS)
        with self.assertRaises(ValueError):
            game.call("join_match", {"model_no": number + 1})
        try:
            reply = game.call("join_match", {"model_no": number})
            self.assertEqual(reply["model_no"], number)
            self.assertFalse(launcher.lounge.ready(self.work, 1))
            self.assertTrue(launcher.lounge.ready(self.work, number))
            self.spawn.assert_not_called()
        finally:
            if game.match:
                game.match.close()
                self.assertTrue(game.match.exited.wait(4))
