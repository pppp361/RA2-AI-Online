"""MCP bridge regressions. No child process, graphics, network or retail data."""

import json
import threading
import unittest
from unittest.mock import patch

if __package__:
    from . import launcher, server
else:
    import launcher
    import server


def request(method, **params):
    return {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}


SETTINGS = {"map": "XTN04T2.MAP", "seed": 1349, "seat": 3, "max_orders": 2, "cooldown_ticks": 15}


def ready(match):
    match.receive({"event": "ready", "schema": server.SCHEMA, "observation": {}})


class TestServer(unittest.TestCase):
    def test_handshakes_and_notifications_never_launch(self):
        legacy = server.Server()
        modern = server.Server()
        meta = {server.PREFIX + "protocolVersion": server.MODERN,
                server.PREFIX + "clientCapabilities": {}}
        with patch.object(server.Match, "listen") as listen:
            greeting = legacy.handle(request("initialize", protocolVersion="2025-06-18"))
            self.assertEqual(greeting["result"]["protocolVersion"], "2025-06-18")
            legacy.handle({"jsonrpc": "2.0", "method": "notifications/initialized"})
            legacy_list = legacy.handle(request("tools/list"))["result"]
            self.assertNotIn("ttlMs", legacy_list)
            self.assertNotIn("cacheScope", legacy_list)
            tools = legacy_list["tools"]
            self.assertEqual({tool["name"] for tool in tools}, {
                "join_match", "match_status", "state", "build_options", "cell", "placement",
                "orders", "send_chat", "quit", "super_weapons", "enter_building", "enter_vehicle", "transfer_assets",
                "place_beacon", "set_beacon_text", "remove_beacon", "knowledge_search", "describe_types",
                "map_overview", "map_view", "map_search", "find_placement", "watch_events",
                "repack_mcv", "map_static", "map_static_view", "map_features", "map_preview",
            })
            discovery = modern.handle(request("server/discover", _meta=meta))
            self.assertIn(server.MODERN, discovery["result"]["supportedVersions"])
            listing = modern.handle(request("tools/list", _meta=meta))["result"]
            self.assertEqual(listing["tools"], tools)
            for method, result in (("server/discover", discovery["result"]), ("tools/list", listing)):
                with self.subTest(method=method):
                    self.assertEqual(result.get("ttlMs"), 0)
                    self.assertEqual(result.get("cacheScope"), "private")
            notification = request("tools/call", name="join_match")
            del notification["id"]
            self.assertIsNone(legacy.handle(notification))
            bad = legacy.handle(request("tools/call", name="join_match", arguments={"seed": 7}))
            self.assertTrue(bad["result"]["isError"])
            self.assertNotIn("resultType", bad["result"])
            status = modern.handle(request("tools/call", _meta=meta, name="match_status",
                                           arguments={"match_id": "missing"}))["result"]
            self.assertTrue(status["isError"])
            self.assertEqual(status.get("resultType"), "complete")
            self.assertNotIn("ttlMs", status)
            listen.assert_not_called()

    def test_country_and_color_follow_the_house_and_longest_chat_reference(self):
        match = server.Match()
        match.on_launch(SETTINGS)
        match.receive({"event": "ready", "schema": server.SCHEMA, "observation": {}, "players": [
            {"seat": 1, "owner": "A", "color_scheme": "DarkBlue", "country_code": "Alliance"},
            {"seat": 3, "owner": "B", "color_scheme": "DarkSky", "country_code": "Arabs"},
            {"seat": 5, "owner": "C", "color_scheme": "DarkRed", "country_code": "Confederation"},
            {"seat": 6, "owner": "D", "color_scheme": "Magenta", "country_code": "Africans"},
        ]})
        opening = match.status()
        self.assertEqual([(p["seat"], p["country"]) for p in opening["players"]],
                         [(1, "韩国"), (3, "伊拉克"), (5, "古巴"), (6, "利比亚")])
        match.receive({"event": "communications", "beacons": [], "messages": [
            {"kind": "chat", "text": "天蓝色打粉红色，浅蓝色撤"},
            {"kind": "beacon_text", "text": "红方和蓝色守这里"},
        ]})
        result = match.deliver({"event": "orders"})
        self.assertEqual(next(iter(result)), "messages")
        self.assertEqual([[r["owner"] for r in m["player_refs"]] for m in result["messages"]],
                         [["B", "D"], ["C", "A"]])
        self.assertEqual(result["messages"][0]["player_refs"][0]["country"], "伊拉克")
        self.assertNotIn("messages", match.status())

    def test_power_panel_in_opening_and_late_replies_preserves_engine_readiness(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        power = {"type_name": "SpyPlaneSpecial", "ui_name": "Name:SpyP",
                 "remaining_seconds": 0, "remaining_frames": 7, "ready": False, "can_fire": False}
        match.receive({"event": "ready", "schema": server.SCHEMA,
                       "players": [{"seat": 2, "owner": "C", "color_scheme": "DarkRed",
                                    "country_code": "Arabs"}],
                       "observation": {"super_weapons": [power.copy()], "public_super_timers": []}})
        active = match.status()["observation"]["super_weapons"][0]
        self.assertEqual((active["name"], active["countdown"], active["can_fire"]),
                         ("侦察机", "00:00", False))
        args = {"match_id": match.id, "include_catalog": True}
        with self.assertRaises(ValueError):
            game.call("super_weapons", {**args, "owner": "C"})
        with patch.object(server, "REPLY_SECONDS", 0):
            game.call("super_weapons", args)
        self.assertEqual(json.loads(match.commands.get_nowait()),
                         {"cmd": "super_weapons", "include_catalog": True})
        match.receive({"event": "super_weapons", "super_weapons": [], "catalog": [power.copy()],
                       "public_super_timers": [{"owner": "C", "ui_name": "Name:Nuke",
                                                "type_name": "NukeSpecial", "remaining_seconds": 127}]})
        reply = match.status()["late_reply"]
        self.assertEqual(reply["catalog"][0]["name"], "侦察机")
        self.assertEqual(reply["super_weapons"], [])
        timer = reply["public_super_timers"][0]
        self.assertEqual((timer["name"], timer["countdown"], timer["color"], timer["country"]),
                         ("核弹", "02:07", "红色", "伊拉克"))

    def test_beacons_have_no_arbitrary_sender_and_use_the_real_label_limit(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        ready(match)
        handle = {"match_id": match.id}
        for name, args in [
            ("place_beacon", {"x": 1, "y": 2, "text": "🚩" * 64}),
            ("place_beacon", {"x": 1, "y": 2, "text": "撤退\n集合"}),
            ("place_beacon", {"x": -1, "y": 2}),
            ("set_beacon_text", {"slot": 1, "text": "看这里", "house": 0}),
            ("remove_beacon", {"slot": 3}),
        ]:
            with self.assertRaises(ValueError):
                game.call(name, {**handle, **args})
        self.assertTrue(match.commands.empty())
        for name, args in [
            ("place_beacon", {"x": 55, "y": 57, "text": "守" + "🚩" * 63}),
            ("set_beacon_text", {"slot": 0, "text": "集合"}),
            ("remove_beacon", {"slot": 0}),
        ]:
            self.assertFalse(server.TOOLS[name]["annotations"]["readOnlyHint"])
            with patch.object(server, "REPLY_SECONDS", 0):
                game.call(name, {**handle, **args})
            self.assertEqual(json.loads(match.commands.get_nowait()), {"cmd": name, **args})
            match.receive({"event": name, "queued": True, "slot": 0})
            self.assertTrue(match.status()["late_reply"]["queued"])

    def test_maps_are_bounded_and_only_the_host_controls_sight(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch({**SETTINGS, "full_map": True})
        ready(match)
        self.assertTrue(match.status()["full_map"])
        handle = {"match_id": match.id}
        for name, bad in [
            ("map_view", {"center": [1]}),
            ("map_view", {"center": [1, 2], "radius": 33}),
            ("map_overview", {"full_map": True}),
            ("map_search", {"target": "hidden"}),
            ("find_placement", {"center": [2, 4], "type_name": "NAWEAP", "radius": 17}),
            ("watch_events", {"timeout_seconds": 21}),
        ]:
            with self.assertRaises(ValueError):
                game.call(name, {**handle, **bad})
        self.assertTrue(match.commands.empty())
        with patch.object(server, "REPLY_SECONDS", 0):
            game.call("map_view", {**handle, "center": [2, 4], "layers": ["height"]})
        self.assertEqual(json.loads(match.commands.get_nowait()),
                         {"cmd": "map_view", "center": [2, 4], "layers": ["height"]})
        match.receive({"event": "communications", "messages": [], "beacons": [
            {"x": 2, "y": 4, "slot": 0}, {"x": 1, "y": 4, "slot": 1}]})
        match.receive({"event": "map_view", "origin": [2, 4], "end_exclusive": [5, 5],
                       "resolution": 2, "rows": ["B."]})
        reply = match.status()["late_reply"]
        self.assertEqual(reply["rows"], ["!."])
        self.assertEqual(len(reply["beacons"]), 1)

    def test_watch_retains_unmatched_events_and_never_acknowledges_an_order(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        ready(match)
        args = {"match_id": match.id, "timeout_seconds": 0}
        with patch.object(server, "REPLY_SECONDS", 0):
            game.call("orders", {"match_id": match.id, "orders": [{"action": "deploy", "unit": 7}]})
        match.receive({"event": "battle_events", "events": [{"kind": "under_attack", "tick": 38}]})
        match.receive({"event": "communications", "messages": [
            {"kind": "chat", "text": "集合"}, {"kind": "beacon_text", "x": 4, "y": 8}], "beacons": []})
        self.assertEqual(match.pending, "orders")
        match.receive({"event": "orders", "results": [{"queued": True}]})
        self.assertTrue(match.status()["late_reply"]["results"][0]["queued"])
        filtered = game.call("watch_events", {**args, "events": ["beacon"]})
        self.assertEqual([e["kind"] for e in filtered["events"]], ["beacon_text"])
        remaining = game.call("watch_events", args)
        self.assertEqual([e["kind"] for e in remaining["events"]], ["under_attack", "chat"])
        self.assertTrue(game.call("watch_events", args)["timed_out"])
        match.receive({"event": "finished", "reason": "victory"})
        self.assertEqual(game.call("watch_events", args)["status"], "finished")

    def test_player_messages_lead_any_tool_reply_without_watch_or_state(self):
        game = server.Server()
        game.initialized = True
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        ready(match)
        incoming = [{"kind": "chat", "tick": i, "sender": "P", "text": str(i)} for i in range(80)]
        incoming.extend({"kind": kind, "x": 55, "y": 57, "text": "守住这里", "slot": 1}
                        for kind in ("beacon_placed", "beacon_text", "beacon_removed"))
        match.receive({"event": "communications", "messages": incoming, "beacons": []})
        match.receive({"event": "battle_events", "events": [{"kind": "under_attack"}] * 300})
        handle = {"match_id": match.id}
        game.handle(request("ping"))
        stale = game.handle(request("tools/call", name="match_status", arguments={"match_id": "old"}))
        self.assertNotIn("messages", json.loads(stale["result"]["content"][0]["text"]))
        call = request("tools/call", name="orders",
                       arguments={**handle, "orders": [{"action": "deploy", "unit": 3}]})
        with patch.object(server, "REPLY_SECONDS", 0):
            text = game.handle(call)["result"]["content"][0]["text"]
        self.assertTrue(text.startswith('{"messages":'))
        data = json.loads(text)
        self.assertEqual(data["status"], "pending")
        self.assertEqual([m["text"] for m in data["messages"]], [m["text"] for m in incoming])
        self.assertEqual([m["message_id"] for m in data["messages"]], list(range(1, 84)))
        match.receive({"event": "orders", "results": [{"queued": True}]})
        self.assertNotIn("messages", game.call("match_status", handle))
        match.receive({"event": "communications", "messages": incoming[:1], "beacons": []})
        with patch.object(match, "request", return_value={"event": "map_overview", "rows": ["x"*20000]}):
            view = game.call("map_overview", handle)
        self.assertEqual(next(iter(view)), "messages")
        self.assertEqual(view["messages"][0]["message_id"], 84)

    def test_chat_wakes_a_filtered_watch_and_preserves_the_battle_filter(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        ready(match)
        args = {"match_id": match.id, "events": ["production_ready"], "timeout_seconds": 3}
        waiting = threading.Event()
        wait = match.changed.wait

        def signal_wait(timeout):
            waiting.set()
            return wait(timeout)

        received = []
        with patch.object(match.changed, "wait", side_effect=signal_wait):
            thread = threading.Thread(target=lambda: received.append(game.call("watch_events", args)))
            thread.start()
            self.assertTrue(waiting.wait(1))
            match.receive({"event": "communications", "messages": [{"kind": "chat", "text": "撤退"}],
                           "beacons": []})
            thread.join(1)
            self.assertFalse(thread.is_alive())
        self.assertEqual(received[0]["events"], [])
        self.assertEqual(received[0]["messages"][0]["text"], "撤退")
        self.assertFalse(received[0]["timed_out"])
        self.assertEqual(received[0]["wake_reason"], "communications")

    def test_output_failure_does_not_consume_and_new_messages_during_write_are_kept(self):
        match = server.Match()
        match.on_launch(SETTINGS)
        ready(match)
        packet = {"event": "communications", "messages": [{"kind": "chat", "text": "集合"}],
                  "beacons": []}
        match.receive(packet)

        def fail_write(response):
            raise BrokenPipeError()

        with self.assertRaises(BrokenPipeError):
            server.tool_response(1, {"event": "state"}, False, match, write=fail_write)
        sent = []

        def write(response):
            sent.append(json.loads(response["result"]["content"][0]["text"]))
            match.receive(packet)

        server.tool_response(2, {"event": "orders"}, False, match, write=write)
        self.assertEqual([m["message_id"] for m in sent[0]["messages"]], [1])
        self.assertEqual([m["message_id"] for m in match.status()["messages"]], [2])
        self.assertNotIn("messages", match.status())

    def test_watch_reports_backlog_and_bounds_a_single_reply(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        ready(match)
        for offset in range(0, 320, 64):
            match.receive({"event": "battle_events", "events": [
                {"kind": "under_attack", "tick": offset + i} for i in range(64)]})
        call = {"match_id": match.id, "timeout_seconds": 0}
        first = game.call("watch_events", call)
        self.assertEqual(first["events_dropped"], 64)
        self.assertTrue(first["more"])
        self.assertEqual([e["tick"] for e in first["events"]], list(range(64, 96)))
        second = game.call("watch_events", call)
        self.assertNotIn("events_dropped", second)
        self.assertEqual(second["events"][0]["tick"], 96)

    def test_only_current_ready_match_can_send_bounded_orders(self):
        game = server.Server()
        with patch.object(server.Match, "listen"):
            joined = game.call("join_match", {})
            self.assertEqual(joined["status"], "registering")
            game.match.registered.set()
            self.assertEqual(game.match.status()["status"], "waiting_for_human")
            self.assertNotIn("seed", joined)
            with self.assertRaises(ValueError):
                game.call("join_match", {})
        match = game.match
        handle = {"match_id": joined["match_id"]}
        args = {**handle, "orders": [{"action": "deploy", "unit": 8}]}
        with self.assertRaises(ValueError):
            game.call("orders", args)
        match.on_launch({**SETTINGS, "private": "do not expose"})
        expected = {**handle, **SETTINGS, "status": "starting"}
        self.assertEqual(game.call("match_status", handle), expected)
        with self.assertRaises(ValueError):
            game.call("orders", args)
        ready(match)
        self.assertEqual(game.call("match_status", handle)["status"], "ready")
        for change in ({"match_id": "old"}, {"orders": args["orders"] * 3},
                       {"orders": args["orders"] * 33},
                       {"orders": [{"action": "attack", "unit": 8}]}, {"cmd": "tick"}):
            with self.assertRaises(ValueError):
                game.call("orders", args | change)
        self.assertTrue(match.commands.empty())
        with patch.object(server, "REPLY_SECONDS", 0):
            game.call("orders", {**handle, "orders": args["orders"] * SETTINGS["max_orders"]})
        queued = json.loads(match.commands.get_nowait())
        self.assertEqual(len(queued["orders"]), SETTINGS["max_orders"])
        match.receive({"event": "finished", "reason": "won"})
        self.assertEqual(game.call("match_status", {"match_id": match.id})["status"], "finished")
        with self.assertRaises(ValueError):
            game.call("orders", args)

    def test_start_returns_first_view_and_wait_timeout_keeps_same_invitation(self):
        match = server.Match()
        match.registered.set()
        self.assertEqual(match.wait_for_start(0)["status"], "waiting_for_human")
        self.assertFalse(match.cancel.is_set())
        match.on_launch(SETTINGS)
        match.receive({"event": "ready", "schema": server.SCHEMA, "observation": {"tick": 1}})
        result = match.wait_for_start(0)
        self.assertEqual((result["status"], result["observation"]["tick"]), ("ready", 1))
        self.assertNotIn("observation", match.status())

    def test_messages_do_not_complete_a_pending_command_or_leak_to_the_next_match(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        ready(match)
        handle = {"match_id": match.id}
        with patch.object(server, "REPLY_SECONDS", 0):
            game.call("send_chat", {**handle, "text": "明白", "channel": "team"})
        self.assertEqual(json.loads(match.commands.get_nowait()),
                         {"cmd": "send_chat", "text": "明白", "channel": "team"})
        beacon = {"x": 55, "y": 57, "text": "集合", "slot": 0}
        match.receive({"event": "communications", "messages": [{"kind": "chat", "text": "你好"}],
                       "beacons": [beacon]})
        status = match.status()
        self.assertEqual(status["command"], "send_chat")
        self.assertEqual(status["messages"][0]["text"], "你好")
        match.receive({"event": "send_chat", "queued": True})
        self.assertTrue(match.status()["late_reply"]["queued"])
        self.assertEqual(match.status()["beacons"], [beacon])
        self.assertNotIn("messages", match.status())
        match.receive({"event": "communications", "messages": [], "beacons": []})
        self.assertEqual(match.status()["beacons"], [])
        self.assertNotIn("messages", server.Match().status())
        for changes in ({"text": "  "}, {"text": "中\n文"}, {"text": "😀" * 56},
                        {"text": "x", "channel": "hidden"}, {"text": "x", "sender": "forged"}):
            with self.assertRaises(ValueError):
                game.call("send_chat", {**handle, **changes})

    def test_quit_cancels_waiter_and_next_registration_rejects_stale_id(self):
        game = server.Server()
        match = game.match = server.Match()
        handle = {"match_id": match.id}
        self.assertEqual(game.call("quit", handle)["status"], "closing")
        self.assertTrue(match.cancel.is_set())
        with patch.object(launcher, "wait_for_human", return_value=None) as wait:
            match._read()
            wait.assert_called_once_with(match.cancel, match.on_launch, match.registered,
                                         model_no=None, display_name=None, on_lobby=match.on_lobby)
        status = game.call("match_status", handle)
        self.assertEqual(status["result"]["reason"], "cancelled")
        self.assertTrue(status["exited"])
        with patch.object(server.Match, "listen"):
            game.call("join_match", {})
        with self.assertRaises(ValueError):
            game.call("quit", handle)
        self.assertFalse(game.match.cancel.is_set())

    def test_human_base_is_explicit_and_does_not_change_the_next_target(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        permissions = {"assist_human": True, "transfer_to": [1]}
        match.receive({"event": "ready", "schema": server.SCHEMA, "permissions": permissions,
                       "players": [{"seat": 1, "owner": "H", "controller": "human", "relation": "ally"},
                                   {"seat": 3, "owner": "M", "controller": "model", "relation": "own"}],
                       "observation": {}})
        self.assertEqual(match.status()["permissions"], permissions)
        handle = {"match_id": match.id}
        with patch.object(server, "REPLY_SECONDS", 0):
            game.call("state", {**handle, "base": "human"})
            self.assertEqual(json.loads(match.commands.get_nowait()), {"cmd":"state", "base":"human"})
            match.receive({"event":"state", "base":"human", "relations":{"M":"ally"},
                           "observation":{"house":{"name":"H"}}})
            status = match.status()
            self.assertEqual(status["late_reply"]["observation"]["house"]["relation"], "own")
            self.assertEqual(status["players"][1]["relation"], "own")
            game.call("orders", {**handle, "orders":[{"action":"stop","unit":4}]})
            self.assertNotIn("base", json.loads(match.commands.get_nowait()))

    def test_transfer_only_from_primary_base_uses_order_budget(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        ready(match)
        args = {"match_id": match.id, "objects": [4, 9], "recipient_seat": 1}
        for change in ({"base":"human"}, {"recipient_seat":0}, {"objects":[1,2,3]}):
            with self.assertRaises(ValueError):
                game.call("transfer_assets", args | change)
        self.assertTrue(match.commands.empty())
        with patch.object(server,"REPLY_SECONDS",0):
            game.call("transfer_assets", args)
        self.assertEqual(json.loads(match.commands.get_nowait()), {
            "cmd":"transfer_assets", "objects":[4,9], "recipient_seat":1})

    def test_enter_tools_use_the_single_order_queue(self):
        for action in ("enter_building", "enter_vehicle"):
            game = server.Server()
            match = game.match = server.Match()
            match.on_launch(SETTINGS)
            ready(match)
            with patch.object(server, "REPLY_SECONDS", 0):
                game.call(action, {"match_id": match.id, "unit": 20, "target": 99})
            self.assertEqual(json.loads(match.commands.get_nowait()), {
                "cmd": "orders", "orders": [{"action": action, "unit": 20, "target": 99}]})

    def test_quit_while_starting_closes_only_this_match_once(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        handle = {"match_id": match.id}
        self.assertEqual(game.call("quit", handle)["status"], "closing")
        ready(match)
        self.assertEqual(game.call("quit", handle)["status"], "closing")
        self.assertIsNone(match.commands.get_nowait())
        self.assertTrue(match.commands.empty())
        with self.assertRaises(ValueError):
            game.call("state", handle)

    def test_late_ack_cannot_be_mistaken_for_state_or_trigger_a_retry(self):
        game = server.Server()
        match = game.match = server.Match()
        match.on_launch(SETTINGS)
        ready(match)
        handle = {"match_id": match.id}
        batch = [{"action": "build", "type_name": "NAPOWR"}]
        with patch.object(server, "REPLY_SECONDS", 0):
            result = game.call("orders", {**handle, "orders": batch})
            self.assertEqual(result["status"], "pending")
            self.assertEqual(json.loads(match.commands.get_nowait()), {"cmd": "orders", "orders": batch})
            with self.assertRaises(ValueError):
                game.call("orders", {**handle, "orders": batch})
            event = {"event": "orders", "tick": 22, "results": [{"queued": True}]}
            match.receive(event)
            with self.assertRaises(ValueError):
                game.call("state", handle)
            self.assertTrue(match.commands.empty())
            self.assertEqual(game.call("match_status", handle)["late_reply"], event)
            self.assertNotIn("late_reply", game.call("match_status", handle))
            game.call("state", handle)
            self.assertEqual(json.loads(match.commands.get_nowait()), {"cmd": "state"})
            match.receive(server.fatal("lost peer"))
            self.assertEqual(game.call("match_status", handle)["status"], "failed")


if __name__ == "__main__":
    unittest.main()
