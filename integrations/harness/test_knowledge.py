"""Offline tests of the same delivery boundary used by MCP, with no running game."""

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from . import server
from .test_server import SETTINGS


class TestKnowledge(unittest.TestCase):
    def setUp(self):
        self.game = server.Server()
        self.match = self.game.match = server.Match()
        self.match.on_launch(SETTINGS)
        self.match.receive({
            "event": "ready", "schema": server.SCHEMA,
            "observation": {"units": [{"type_name": "HTNK", "id": i} for i in (1, 2)]},
            "type_rules": {"HTNK": {"strength": 515, "ui_name": "Name:HTNK"},
                           "FOGSECRET": {"strength": 17}},
        })

    def call(self, name, **args):
        return self.game.call(name, {"match_id": self.match.id, **args})

    def test_first_actual_reply_only_and_never_leak_an_unseen_map_type(self):
        first = self.call("match_status")
        self.assertEqual(list(first["new_types"]), ["HTNK"])
        self.assertIn("犀牛", first["new_types"]["HTNK"])
        self.assertNotIn("FOGSECRET", str(first))
        data = {"event": "map_view", "objects": [{"type_name": "HTNK", "id": 42}]}
        self.assertNotIn("new_types", self.match.deliver(data))
        self.assertIn("HTNK", server.Match().deliver(data)["new_types"])
        detail = self.call("describe_types", types=["犀牛", "FOGSECRET"])["objects"]
        self.assertEqual(detail[0]["type_name"], "HTNK")
        self.assertEqual(detail[0]["rules"]["strength"], 515)
        self.assertTrue(detail[0]["details"])
        self.assertEqual(detail[1]["status"], "unknown")
        self.assertEqual(self.call("knowledge_search", query="fogsecret")["results"], [])
        self.assertTrue(self.match.commands.empty())

    def test_chat_priority_failed_write_late_reply_and_multiple_observation_paths(self):
        self.match.receive({"event": "communications", "messages": [
            {"kind": "chat", "text": "NAPOWR"}], "beacons": []})
        data = {"late_reply": {"event": "map_overview", "resources": [{"kind": "ore"}],
                               "enemy_groups": [{"types": {"MTNK": 2}}]}}
        with self.assertRaises(OSError):
            self.match.deliver(data, self.fail_write)
        reply = self.match.deliver(data)
        self.assertEqual(next(iter(reply)), "messages")
        self.assertEqual(set(reply["new_types"]), {"MTNK", "ore"})
        self.assertNotIn("new_types", self.match.deliver(data))
        self.match.receive({"event": "battle_events", "events": [
            {"kind": "enemy_spotted", "type_name": "FV"}]})
        self.assertIn("FV", self.call("watch_events", timeout_seconds=0)["new_types"])
        build = {"event": "build_options", "options": [{"type_name": "NAPOWR", "cost": 614}]}
        self.assertIn("NAPOWR", self.match.deliver(build)["new_types"])
        self.assertEqual(self.call("describe_types", types=["napowr"])["objects"][0]["last_build_cost"], 614)

    @staticmethod
    def fail_write(_):
        raise OSError("closed")

    def test_search_ground_and_localized_fallback_never_mark_unknown_land(self):
        self.call("match_status")
        with patch.object(server, "REPLY_SECONDS", 0):
            self.call("map_search", target="coast")
        self.match.receive({"event": "map_search", "results": [{"x": 20, "y": 32}]})
        self.assertIn("coast", self.call("match_status")["new_types"])
        blank = {"event": "map_view", "rows": ["??  "]}
        self.assertNotIn("new_types", self.match.deliver(blank))
        data = {"event": "map_search", "results": [{"type_name": "XMOD", "health": 7, "id": 42}]}
        self.match.type_rules["xmod"] = {"ui_name": "Name:GuardianGI", "category": "Infantry"}
        self.assertIn("重装大兵", self.match.deliver(data)["new_types"]["XMOD"])
        card = self.call("describe_types", types=["XMOD"])["objects"][0]
        self.assertNotIn("health", card)
        self.assertNotIn("id", card)

    def test_edit_reload_collisions_and_recovery(self):
        from .knowledge import Knowledge
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "custom.toml"
            self.match.knowledge = Knowledge(path)
            path.write_text('[HTNK]\naliases=["铁牛"]\nsummary="重甲突击"\n', encoding="utf-8")
            self.assertIn("重甲突击", self.call("match_status")["new_types"]["HTNK"])
            path.write_text('[HTNK]\naliases=["铁牛"]\n[MYMOD]\nname="新载具"\n'
                            'aliases=["铁牛","ABC"]\ndetails="我的补充资料"\n', encoding="utf-8")
            answer = self.call("describe_types", types=["铁牛", "ａｂｃ", "犀牛"])["objects"]
            self.assertEqual(answer[0]["status"], "ambiguous")
            self.assertEqual(set(answer[0]["candidates"]), {"MYMOD", "HTNK"})
            self.assertEqual(answer[1]["details"], "我的补充资料")
            self.assertEqual(answer[2]["type_name"], "HTNK")
            self.assertEqual(self.call("knowledge_search", query="新载")["results"][0]["type_name"], "MYMOD")
            path.write_text("[MYMOD", encoding="utf-8")
            reply = self.call("describe_types", types=["ABC"])
            self.assertIn("knowledge_warning", reply)
            self.assertEqual(reply["objects"][0]["type_name"], "MYMOD")
            path.write_text('[MYMOD]\nname="新名字"\n', encoding="utf-8")
            reply = self.call("describe_types", types=["MYMOD"])
            self.assertNotIn("knowledge_warning", reply)
            self.assertEqual(reply["objects"][0]["name"], "新名字")
