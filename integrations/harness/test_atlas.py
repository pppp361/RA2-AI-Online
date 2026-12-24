"""Small deterministic checks for pregame permissions and native chat transport."""
import json
from pathlib import Path
import tempfile
import threading
import time
import unittest
from unittest.mock import patch

from . import atlas, launcher, lounge, server


class StudyTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(patch.object(launcher, "WORK", self.root))
        self.enterContext(patch.object(atlas, "warm"))
        self.match = server.Match()
        self.match.registered.set()

    def test_selection_wakes_once_and_withdrawal_blocks_old_preview(self):
        path = self.root / "selection.json"
        for name in ("a", "b"):
            path.write_text(json.dumps({"sha256": name * 64, "map": name + ".map"}))
            self.match.on_lobby(1, "one", [])
            wake = self.match.wait_for_start(0)
            self.assertTrue(wake["map_changed"])
            self.assertEqual(wake["static_map"]["map"], name + ".map")
            self.assertNotIn("map_changed", self.match.wait_for_start(0))
        with patch.object(atlas, "query", side_effect=lambda *_: path.unlink()):
            with self.assertRaises(ValueError):
                self.match.static_read("map_preview", {})
        self.match.on_lobby(1, "one", [])
        self.assertNotIn("static_map", self.match.wait_for_start(0))

    def test_preview_is_a_separate_mcp_image_and_does_not_drop_departure(self):
        self.match.receive({"event": "communications", "beacons": [], "messages": [
            {"kind": "player_left", "sender": "two", "sender_seat": 5, "reason": "left"}]})
        result = server.tool_response(1, {"event": "map_preview", "_png": "iVBORw=="}, False, self.match)
        text, image = result["result"]["content"]
        self.assertNotIn("_png", text["text"])
        self.assertEqual(json.loads(text["text"])["messages"][0]["sender_seat"], 5)
        self.assertEqual(image, {"type": "image", "mimeType": "image/png", "data": "iVBORw=="})
        self.assertEqual(self.match.snapshot()["departures"][0]["sender"], "two")

    def test_native_alias_and_lobby_round_trip(self):
        stop = threading.Event()
        for i, post in enumerate([{"alias": 1, "text": "青龙"}, {"alias": None, "text": "看地图"}]):
            (self.root / f"post-{i}.json").write_text(json.dumps(post))
        thread = threading.Thread(target=launcher.watch_lobby, args=(stop, 0))
        thread.start()
        try:
            file = self.root / "chat.json"
            end = time.monotonic() + 4
            while not file.exists() and time.monotonic() < end:
                time.sleep(0.03)
            self.assertEqual(lounge.display(self.root, 1), "青龙")
            self.assertIn("玩家  看地图", json.loads(file.read_bytes()))
            lounge.send(self.root, 1, "收到")
            while "青龙  收到" not in json.loads(file.read_bytes()) and time.monotonic() < end:
                time.sleep(0.03)
            self.assertIn("青龙  收到", json.loads(file.read_bytes()))
        finally:
            stop.set()
            thread.join(3)
