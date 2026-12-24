"""Install the local ra2_ai stdio service without starting a game or a model."""

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib

if __package__:
    from . import launcher
else:
    import launcher

NAME = "ra2_ai"
JSON_KEYS = ("mcpServers", "servers")
BEGIN = "# BEGIN RA2 AI Online MCP"
END = "# END RA2 AI Online MCP"


def probe(command, args):
    """Exercise initialize and tools/list over the actual stdio transport."""
    packets = [
        {"id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "ra2-ai-setup", "version": "1.0.0"}}},
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/list"},
    ]
    data = "".join(json.dumps({"jsonrpc": "2.0", **p}) + "\n" for p in packets)
    process = subprocess.run([command, *args], cwd=launcher.ROOT, input=data.encode(),
                             capture_output=True, timeout=30, check=True)
    replies = {item["id"]: item["result"] for item in map(json.loads, process.stdout.splitlines())}
    info = replies[1]["serverInfo"]
    names = {t["name"] for t in replies[2]["tools"]}
    required = {"join_match", "match_status", "state", "orders", "send_chat"}
    if info["name"] != "ra2-ai" or not required <= names:
        raise ValueError("Unexpected game server or missing tools.")
    return f"MCP OK: {info['name']} {info['version']}, {len(names)} tools. No match joined."


def read_file(path):
    return path.read_bytes() if path.exists() else None


def save(path, old, text):
    """Keep the original available and never overwrite a concurrent edit."""
    path.parent.mkdir(parents=True, exist_ok=True)
    newline = "\r\n" if old and b"\r\n" in old else "\n"
    data = text.replace("\n", newline).encode("utf8")
    if old and old.startswith(b"\xef\xbb\xbf"):
        data = b"\xef\xbb\xbf" + data
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".ra2-ai-", delete=False) as tmp:
        tmp.write(data)
    file = Path(tmp.name)
    try:
        if read_file(path) != old:
            raise ValueError("Configuration changed during installation. Run setup again.")
        if old is not None:
            backup = path.with_name(f"{path.name}.ra2-ai-{time.time_ns()}.bak")
            shutil.copy2(path, backup)
            print(f"Backup: {backup}")
        file.replace(path)
    finally:
        file.unlink(missing_ok=True)


def same_server(entry, command, args):
    return (isinstance(entry, dict) and entry.get("enabled", True)
            and isinstance(entry.get("command"), str) and Path(entry["command"]) == Path(command)
            and isinstance(entry.get("args"), list)
            and len(entry["args"]) == len(args)
            and entry["args"][:-1] == args[:-1] and isinstance(entry["args"][-1], str)
            and Path(entry["args"][-1]) == Path(args[-1]))


def json_server(key, command, args):
    entry = {"command": command, "args": args}
    if key == "servers":
        entry["type"] = "stdio"
    return entry


def unique_object(pairs):
    # The default JSON decoder silently drops all but the last duplicate.
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("Duplicate JSON keys. Merge the exported server manually.")
    return obj


def edit_json(path, old, src, command, args, check_only, key):
    doc = json.loads(src, object_pairs_hook=unique_object) if src.strip() else {}
    if not isinstance(doc, dict):
        raise ValueError("Expected a JSON object. Use the generic export for other formats.")
    present = [name for name in JSON_KEYS if name in doc]
    if len(present) > 1 or (key and present and key not in present):
        raise ValueError("Conflicting server lists. Review the file and merge the export manually.")
    key = key or (present[0] if present else "mcpServers")
    services = doc.setdefault(key, {})
    if not isinstance(services, dict):
        raise ValueError(f"Expected a JSON object under {key}.")
    if NAME in services:
        entry = services[NAME]
        if (same_server(entry, command, args) and entry.get("type", "stdio") == "stdio"
                and not entry.get("disabled") and not entry.get("url")):
            print(f"Already configured: {path}")
            return
        raise ValueError(f"Existing {NAME} entry differs or is disabled. Review {path}.")
    if check_only:
        raise ValueError(f"No matching {NAME} entry in {path}.")
    services[NAME] = json_server(key, command, args)
    save(path, old, json.dumps(doc, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print(f"Configured {key}.{NAME}: {path}")


def edit_config(path, client, command, args, check_only, key=None):
    old = read_file(path)
    src = (old or b"").decode("utf-8-sig").replace("\r\n", "\n")
    if client == "generic":
        return edit_json(path, old, src, command, args, check_only, key)
    if client == "codex":
        config = tomllib.loads(src).get("mcp_servers", {})
        if NAME in config and same_server(config[NAME], command, args):
            print(f"Already configured: {path}")
            return
        if NAME in config:
            raise ValueError(f"Existing {NAME} entry differs. Review {path} before changing it.")
        body = (f"[mcp_servers.{NAME}]\ncommand = {json.dumps(command, ensure_ascii=False)}\n"
                f"args = {json.dumps(args, ensure_ascii=False)}\n"
                'tool_timeout_sec = 630\nenv = { VERA20K_MCP_WAIT_SECONDS = "600" }')
    else:
        # A JSON flow mapping is valid YAML. Insert a single manager server,
        # leaving every other row (including Cordis tags) byte-for-byte intact.
        fields = {"serverName": NAME, "transport": "stdio", "command": command, "args": args,
                  "toolCallTimeoutMs": 90000, "env": {"VERA20K_MCP_WAIT_SECONDS": "45"}}
        body = ("- insert:\n    - id: mcp-server-ra2-ai\n"
                "      name: '@deepseek-ai/dsh-mcp-manager/server'\n"
                "      config: " + json.dumps(fields, ensure_ascii=False))
        block = BEGIN + "\n" + body + "\n" + END
        if block in src:
            print(f"Already configured: {path}")
            return
        if BEGIN in src or END in src or re.search(r"\bra2_ai\b|\bmcp-server-ra2-ai\b", src):
            raise ValueError(f"Existing {NAME} entry differs. Review {path} before changing it.")
        # Cordis uses [] for its initial file. Preserve adjacent user comments.
        src = re.sub(r"(?m)^\s*\[\s*\]\s*(?=#|$)", "", src, count=1) if re.fullmatch(
            r"\s*\[\s*\]\s*", re.sub(r"(?m)#.*$", "", src)) else src
        significant = [s for s in src.splitlines() if s.strip() and not s.lstrip().startswith("#")]
        if significant and (not significant[0].startswith("- ") or
                            any(s.startswith(("---", "...")) for s in significant)):
            raise ValueError(f"Non-standard Cordis document, use the README example in {path}.")
    if check_only:
        raise ValueError(f"No matching {NAME} entry in {path}.")
    new = src + ("" if not src or src.endswith("\n") else "\n") + BEGIN + "\n" + body + "\n" + END + "\n"
    if client == "codex":
        parsed = tomllib.loads(new)["mcp_servers"][NAME]
        if not same_server(parsed, command, args):
            raise ValueError("Generated Codex configuration did not round-trip.")
    save(path, old, new)
    print(f"Configured {NAME}: {path}")


def configure_claude(command, args, check_only):
    # Let the CLI own its user configuration, credentials and file locking.
    cli = shutil.which("claude")
    if not cli:
        raise ValueError("Claude Code CLI unavailable. Use the project .mcp.json example in README.md.")
    if cli.lower().endswith((".cmd", ".bat")) and any(
            c in command + args[-1] for c in '%!&|<>^'):
        raise ValueError("Use a path without cmd.exe metacharacters or the README .mcp.json example.")
    with tempfile.TemporaryDirectory() as tmp:
        def run(*options):
            return subprocess.run([cli, "mcp", *options], cwd=tmp, capture_output=True, timeout=60)

        # An existing registration can be shared only if it uses this exact player folder.
        found = run("get", NAME)
        if found.returncode == 0:
            description = found.stdout.decode("utf8", "replace").replace("\\", "/").casefold()
            if command.casefold() in description and args[-1].casefold() in description:
                print(f"Already configured in Claude Code: {NAME}")
                return
            raise ValueError(f"Claude Code already has a different {NAME} entry. Check claude mcp get {NAME}.")
        if check_only:
            raise ValueError(f"Missing Claude Code server {NAME}.")
        added = run("add", "--scope", "user", "--transport", "stdio", NAME, "--", command, *args)
        if added.returncode:
            raise ValueError(f"Claude Code could not add {NAME}. Check claude mcp get {NAME}.")
        print(f"Configured Claude Code user server: {NAME}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--client", required=True, choices=("codex", "claudecode", "deepseek", "generic"))
    parser.add_argument("--config-path", type=Path)
    parser.add_argument("--config-key", choices=JSON_KEYS)
    parser.add_argument("--profile", choices=("web", "desktop", "sdk"))
    parser.add_argument("--check-only", action="store_true")
    options = parser.parse_args()
    if options.client != "generic" and (options.config_path or options.config_key):
        parser.error("--config-path and --config-key require --client generic")
    if not launcher.PACKAGED or not launcher.GAME.is_file():
        raise ValueError("Use Install.ps1 in the player folder or the source root.")
    command, args = launcher.mcp_stdio()
    status = probe(command, args)
    if options.client == "generic" and options.config_path is None:
        if options.check_only:
            print(status, "No client file checked.")
        else:
            # Keep stdout directly consumable by Agents, including on legacy consoles.
            key = options.config_key or "mcpServers"
            print(json.dumps({key: {NAME: json_server(key, command, args)}}, indent=2))
        return
    print(status)
    if options.client == "generic":
        edit_config(options.config_path.expanduser(), options.client, command, args,
                    options.check_only, options.config_key)
        return
    if options.client == "claudecode":
        configure_claude(command, args, options.check_only)
        return
    if options.client == "codex":
        path = Path(os.getenv("CODEX_HOME") or Path.home() / ".codex") / "config.toml"
    else:
        home = Path(os.getenv("DSH_HOME") or Path.home() / ".dsh")
        if options.profile:
            home = home / "profiles" / options.profile
        path = home / "cordis.patch.yml"
    edit_config(path.expanduser(), options.client, command, args, options.check_only)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError) as exc:
        sys.exit(f"MCP setup failed: {exc}")
