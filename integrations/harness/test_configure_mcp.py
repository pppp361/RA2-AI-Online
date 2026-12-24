"""Registration must preserve unrelated servers and avoid project credentials."""
import json
from pathlib import Path
import tempfile
import tomllib
import unittest

from .configure_mcp import edit_config


class SetupTests(unittest.TestCase):
    def setUp(self):
        tmp = self.enterContext(tempfile.TemporaryDirectory())
        self.root = Path(tmp)
        self.command = "D:/游戏 目录/runtime/python/python.exe"
        self.args = ["-B", "-X", "utf8", "D:/游戏 目录/runtime/harness/server.py"]

    def test_generic_registration_preserves_other_services_and_can_be_checked(self):
        path = self.root / "客户端 目录" / "mcp.json"
        path.parent.mkdir()
        old = b'\xef\xbb\xbf{"other":true,\r\n"mcpServers":{"keep":{"command":"other"}}}\r\n'
        path.write_bytes(old)
        for check in (False, False, True):
            edit_config(path, "generic", self.command, self.args, check)
        data = json.loads(path.read_bytes())
        self.assertTrue(data["other"])
        self.assertEqual(data["mcpServers"]["keep"], {"command": "other"})
        self.assertEqual(data["mcpServers"]["ra2_ai"], {"command": self.command, "args": self.args})
        self.assertEqual([p.read_bytes() for p in path.parent.glob("*.bak")], [old])

    def test_generic_servers_layout_and_missing_file_check(self):
        path = self.root / "mcp.json"
        with self.assertRaises(ValueError):
            edit_config(path, "generic", self.command, self.args, True, "servers")
        self.assertFalse(path.exists())
        edit_config(path, "generic", self.command, self.args, False, "servers")
        data = json.loads(path.read_bytes())
        self.assertEqual(data, {"servers": {"ra2_ai": {
            "type": "stdio", "command": self.command, "args": self.args}}})
        edit_config(path, "generic", self.command, self.args, True)

    def test_generic_unsafe_or_conflicting_documents_are_never_replaced(self):
        path = self.root / "settings.json"
        for old in ('{"mcpServers":{"ra2_ai":{"command":"other"}}}', '{"servers":[]}',
                    '{"mcpServers":{"ra2_ai":{"command":null,"args":null}}}',
                    '{"servers":{},"mcpServers":{}}', '{"k":1,"k":2}', '// custom JSONC', '- id: other'):
            with self.subTest(old=old):
                path.write_text(old, encoding="utf8")
                with self.assertRaises(ValueError):
                    edit_config(path, "generic", self.command, self.args, False)
                self.assertEqual(path.read_text(encoding="utf8"), old)
                self.assertFalse(list(self.root.glob("*.bak")))

    def test_codex_config_can_be_installed_twice_without_changing_other_servers(self):
        path = self.root / "config.toml"
        old = b'# keep\r\n[mcp_servers.other]\r\ncommand = "other"\r\n'
        path.write_bytes(old)
        for check in (False, False, True):
            edit_config(path, "codex", self.command, self.args, check)
        data = tomllib.loads(path.read_text(encoding="utf8"))
        self.assertTrue(path.read_bytes().startswith(old))
        self.assertEqual(data["mcp_servers"]["ra2_ai"]["args"], self.args)
        self.assertEqual([p.read_bytes() for p in self.root.glob("*.bak")], [old])

    def test_conflicting_server_and_check_only_leave_disk_untouched(self):
        path = self.root / "config.toml"
        with self.assertRaises(ValueError):
            edit_config(path, "codex", self.command, self.args, True)
        self.assertFalse(path.exists())
        old = b'[mcp_servers.ra2_ai]\ncommand = "custom"\n'
        path.write_bytes(old)
        with self.assertRaises(ValueError):
            edit_config(path, "codex", self.command, self.args, False)
        self.assertEqual(path.read_bytes(), old)

    def test_cordis_inserts_one_server_alongside_existing_plugins(self):
        for original in ("# keep\n[]\n", "- id: another\n  config: !!js ctx.value\n"):
            with self.subTest(original=original):
                path = self.root / "cordis.patch.yml"
                path.write_text(original, encoding="utf8")
                for check in (False, False, True):
                    edit_config(path, "deepseek", self.command, self.args, check)
                data = path.read_text(encoding="utf8")
                self.assertTrue(data.startswith(original.replace("[]\n", "")))
                self.assertEqual(data.count("- insert:"), 1)
                config = json.loads(data.split("      config: ")[1].splitlines()[0])
                self.assertEqual(config["serverName"], "ra2_ai")
                self.assertEqual(config["command"], self.command)
                self.assertEqual(config["args"], self.args)
