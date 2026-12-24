"""Exercise real MCP requests against committed observations, without a game process."""
import copy
import json
import unittest
from unittest.mock import patch

if __package__:
    from . import server
else:
    import server


def unit(i, owner, code, x, y, category="Unit"):
    return dict(id=i, owner=owner, type_name=code, category=category, x=x, y=y, health=90)


class TestViews(unittest.TestCase):
    def setUp(self):
        self.game = server.Server()
        self.match = self.game.match = server.Match()
        self.match.on_launch(dict(map="test.map", seed=1, seat=2, max_orders=32, cooldown_ticks=0, full_map=True))
        self.obs = dict(tick=7, house={"name": "Model", "credits": 200},
                        units=[unit(1, "Model", "GACNST", 50, 50, "Structure")],
                        contacts=[unit(2, "Blue", "HTNK", 70, 50),
                                  unit(3, "Sky", "MTNK", 50, 51),
                                  unit(4, "Blue", "HTNK", 71, 50)],
                        factories=[{"type_name": "GAPOWR", "progress": 35}],
                        super_weapons=[], public_super_timers=[])
        self.match.receive({"event": "ready", "schema": server.SCHEMA,
                            "observation": copy.deepcopy(self.obs), "players": [
            dict(owner="Blue", seat=1, relation="enemy", color_scheme="DarkBlue", country_code="Arabs"),
            dict(owner="Model", seat=2, relation="own", color_scheme="Gold", country_code="Americans"),
            dict(owner="Sky", seat=4, relation="ally", color_scheme="DarkSky", country_code="Alliance")]})
        self.handle = {"match_id": self.match.id}

    def state(self, **args):
        def respond(line):
            self.assertEqual(json.loads(line), {"cmd": "state"})
            self.match.receive({"event": "state", "observation": copy.deepcopy(self.obs)})
        with patch.object(self.match, "commands") as commands:
            commands.put.side_effect = respond
            return self.game.call("state", {**self.handle, **args})["observation"]

    def test_default_opening_and_distinct_economy_and_full_views(self):
        data = self.match.status()
        self.assertIn("HTNK", data["new_types"])
        view = data["observation"]
        self.assertEqual(view["detail"], "summary")
        self.assertEqual(view["units"], self.obs["units"])
        self.assertNotIn("contacts", view)
        self.assertEqual(view["battlefield"]["forces"]["Blue"]["types"], {"HTNK": 2})
        threat = view["battlefield"]["threats"]
        self.assertEqual(threat["count"], 1)
        self.assertEqual(threat["nearest"]["distance"], 20)
        self.assertEqual(threat["objects"]["Blue"]["HTNK"], [[2, 70, 50, 90]])
        eco = self.state(detail="economy")
        self.assertEqual(eco["unit_counts"], {"GACNST": 1})
        self.assertEqual(eco["nearby_enemy_count"], 1)
        self.assertTrue({"contacts", "units", "battlefield"}.isdisjoint(eco))
        self.assertEqual(eco["factories"], self.obs["factories"])
        self.assertEqual(eco["house"]["country"], "美国")
        self.assertIn("super_weapons", eco)
        full = self.state(detail="full")
        self.assertEqual(full["contacts"], self.obs["contacts"])
        self.assertNotIn("detail", full)
        self.assertEqual(self.state()["detail"], "summary")
        with self.assertRaises(ValueError):
            self.state(detail="hidden")

    def test_economy_defers_contact_introductions_until_visible_by_name(self):
        self.match.status()
        self.obs["contacts"].append(unit(7, "Blue", "APOC", 101, 100))
        with patch.object(server, "REPLY_SECONDS", 0):
            self.game.call("state", {**self.handle, "detail": "economy"})
        self.match.receive({"event": "state", "observation": copy.deepcopy(self.obs)})
        self.assertNotIn("APOC", json.dumps(self.match.status()))
        with patch.object(server, "REPLY_SECONDS", 0):
            self.game.call("state", self.handle)
        self.match.receive({"event": "state", "observation": copy.deepcopy(self.obs)})
        self.assertIn("APOC", self.match.status()["new_types"])

    def test_late_compact_never_consumes_chat_or_leaks_raw_rows(self):
        self.match.status()
        with patch.object(server, "REPLY_SECONDS", 0):
            result = self.game.call("state", {**self.handle, "detail": "compact"})
        self.assertEqual(result["status"], "pending")
        self.match.receive({"event": "communications", "messages": [{"kind": "chat", "text": "守浅蓝色"}],
                            "beacons": [{"slot": 0, "x": 60, "y": 52}]})
        self.match.receive({"event": "state", "observation": copy.deepcopy(self.obs)})
        data = self.match.status()
        self.assertEqual(next(iter(data)), "messages")
        self.assertEqual(data["messages"][0]["player_refs"][0]["seat"], 4)
        obs = data["late_reply"]["observation"]
        self.assertEqual(obs["columns"], ["id", "x", "y", "health"])
        self.assertEqual(obs["contacts"]["Blue"]["Unit"]["HTNK"], [[2, 70, 50, 90], [4, 71, 50, 90]])
        self.assertEqual(obs["units"]["Model"]["Structure"]["GACNST"], [[1, 50, 50, 90]])
        self.assertNotIn("messages", self.match.status())

    def test_summary_limits_details_after_counting_and_uses_current_relations(self):
        self.match.status()
        self.obs["contacts"] += [unit(20+i, "Sky", "E2", 51+i%5, 52) for i in range(70)]
        with patch.object(server, "REPLY_SECONDS", 0):
            self.game.call("state", self.handle)
        self.match.receive({"event": "state", "relations": {"Blue": "ally", "Sky": "enemy"},
                            "observation": self.obs})
        view = self.match.status()["late_reply"]["observation"]
        box = view["battlefield"]
        self.assertEqual(box["threats"]["count"], 71)
        self.assertEqual(box["threats"]["returned"], 64)
        self.assertTrue(box["threats"]["truncated"])
        self.assertEqual(box["forces"]["Sky"]["types"]["E2"], 70)
        self.assertEqual(box["forces"]["Sky"]["concentration"]["count"], 71)
        self.assertNotIn("Blue", box["threats"]["objects"])

    def test_color_seat_and_object_filters_are_applied_together_before_limit(self):
        self.match.status()
        for bad in [dict(target="ore", seat=1), dict(target="objects", color="粉红色"),
                    dict(target="objects", seat=3), dict(target="objects", seat=4, color="蓝色"),
                    dict(target="objects", min_health=8, max_health=7),
                    dict(target="objects", max_health_pct=101), dict(target="objects", types=[]),
                    dict(target="objects", radius=2, inner_radius=3)]:
            with self.assertRaises(ValueError):
                self.game.call("map_search", {**self.handle, **bad})
        self.assertTrue(self.match.commands.empty())
        args = dict(target="objects", color="天蓝色", seat=4, types=["MTNK"], relation="ally",
                    category="Unit", sort="health", max_health=100, limit=3, offset=2)
        with patch.object(server, "REPLY_SECONDS", 0):
            self.game.call("map_search", {**self.handle, **args})
        sent = json.loads(self.match.commands.get_nowait())
        self.assertEqual(sent["filters"], dict(owner="Sky", relation="ally", category="Unit", sort="health",
                                              types=["MTNK"], max_health=100, offset=2))
        self.assertEqual(sent["limit"], 3)
        self.assertNotIn("color", sent)
