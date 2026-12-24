"""Match-local object glossary. Only player-facing replies can unlock a rule row."""

from __future__ import annotations

import json
from pathlib import Path
import sys
import tomllib
import unicodedata

if __package__:
    from . import game_data
else:
    import game_data


HERE = Path(__file__).resolve().parent
BASE = HERE / "knowledge" / "objects.toml"
CUSTOM = (game_data.WORK if game_data.PACKAGED else HERE) / "knowledge" / "custom.toml"
LANGUAGE = HERE / "knowledge/names.ini" if game_data.PACKAGED else game_data.ROOT / "src/i18n/vera20k.zh-CN.ini"
SYMBOLS = {"o": "ore", "g": "gems", "=": "bridge", "~": "water", ":": "road",
           "#": "blocked", ".": "land"}
# LandType indices from src/rules/terrain_rules.rs. Resource presence comes
# from the rendered resource layer, never inferred from a terrain type.
LAND = {0: "land", 1: "road", 2: "water", 3: "rock", 4: "wall", 6: "beach",
        7: "rough", 8: "ice", 9: "railroad", 10: "tunnel"}
CATEGORIES = {"Vehicle": "车辆", "Unit": "地面或水面单位", "Building": "建筑",
              "Structure": "建筑", "Infantry": "步兵", "Aircraft": "飞行器",
              "Defense": "防御或支援建筑", "Ship": "舰船"}


def normalize(text):
    return unicodedata.normalize("NFKC", text).strip().casefold()


def file_version(path):
    try:
        st = path.stat()
    except FileNotFoundError:
        return None
    return st.st_mtime_ns, st.st_size, st.st_ino


def names():
    # UIName can differ from the INI section. Only resolve labels for an
    # existing card or an observed type, never index missions or menu strings.
    try:
        lines = LANGUAGE.read_text(encoding="utf-8-sig").splitlines()
    except (OSError, UnicodeError):
        return {}
    return {k.casefold(): v.strip() for k, sep, v in (line.partition("=") for line in lines)
            if sep and k.casefold().startswith("name:") and v.strip()}


def read_cards(path, previous):
    entries = tomllib.loads(path.read_text(encoding="utf-8-sig"))
    cards = previous.copy()
    seen = set()
    for code, fields in entries.items():
        key = code.casefold()
        if (not code.strip() or code.strip() != code or len(code) > 256 or key in seen
                or not isinstance(fields, dict) or not fields):
            raise ValueError(f"请检查对象表 [{code}]，每个 ID 只能定义一次")
        seen.add(key)
        card = cards.get(key, {"type_name": code, "aliases": []}).copy()
        for field, value in fields.items():
            if field == "aliases":
                if (not isinstance(value, list) or len(value) > 48
                        or any(not isinstance(a, str) or not a.strip() or len(a) > 128 for a in value)):
                    raise ValueError(f"[{code}] aliases 应为非空名称的数组，最多 48 项")
                merged = {normalize(a): a.strip() for a in card["aliases"] + value}
                card["aliases"] = list(merged.values())
                continue
            limit = {"name": 96, "summary": 96, "details": 2000}.get(field)
            if (limit is None or not isinstance(value, str) or not value.strip() or len(value) > limit
                    or (field != "details" and len(value.splitlines()) != 1)):
                raise ValueError(f"[{code}] {field} 字段未知、为空或格式不合要求")
            card[field] = value.strip()
        cards[key] = card
    return cards


def visible_rows(data):
    """Whitelist wire fields. Do not walk chat, arbitrary arguments or the glossary itself."""
    if "late_reply" in data:
        yield from visible_rows(data["late_reply"])
    if obs := data.get("observation"):
        for group in ("units", "contacts", "factories"):
            # Economy shows only a hostile count. Keep unseen contact introductions
            # available until the first reply that actually names those types.
            if group == "contacts" and obs.get("detail") == "economy":
                continue
            for row in obs.get(group, []):
                yield row
                if group == "factories":
                    for code in row.get("queue", []):
                        yield {"type_name": code}
    event = data.get("event")
    if event == "build_options":
        yield from data["options"]
    elif event == "watch_events":
        yield from (row for row in data["events"] if row.get("kind") in
                    ("enemy_spotted", "production_ready", "under_attack", "unit_destroyed",
                     "building_completed"))
    elif event in ("map_view", "map_overview", "map_search"):
        if data.get("results") and data.get("target") in ("water", "coast", "frontier", "open_ground"):
            yield {"type_name": data["target"]}
        yield from data.get("objects", [])
        for group in data.get("enemy_groups", []):
            for code in group.get("types", {}):
                yield {"type_name": code}
        for field in ("resources", "bridges", "results"):
            for row in data.get(field, []):
                if row.get("kind") in ("ore", "gems", "bridge"):
                    yield {"type_name": row["kind"]}
                else:
                    yield row
        symbols = set("".join(data.get("rows", [])))
        for symbol, terrain in SYMBOLS.items():
            if symbol in symbols:
                yield {"type_name": terrain}
    elif event == "cell" and data.get("revealed") and data.get("land_type") in LAND:
        yield {"type_name": LAND[data["land_type"]]}


class Knowledge:
    """One instance per Match. Access serialized with its delivery lock."""

    def __init__(self, custom=CUSTOM):
        self.custom = custom
        self.labels = names()
        self.known = {}
        self.cards = {}
        self.warning = self.version = None
        self.warned = False
        self.refresh()

    def refresh(self):
        """Swap the complete catalog only on a successful parse of the edit."""
        version = None
        try:
            version = file_version(BASE), file_version(self.custom)
            if version == self.version:
                return
            base = read_cards(BASE, {})
            if not self.cards:
                self.cards = base
            self.cards = read_cards(self.custom, base) if version[1] else base
        except (OSError, ValueError, RecursionError) as exc:
            warning = f"知识库未更新，沿用上次有效资料。请检查 {self.custom.name} 和 {BASE.name}。{str(exc)[:180]}"
        else:
            warning = None
        if warning != self.warning or version != self.version:
            self.warned = False
        self.warning, self.version = warning, version

    def card(self, key, observation=None):
        seen = self.known.get(key, {}) if observation is None else observation
        rules = seen.get("rules", {})
        template = self.cards.get(key, {})
        code = seen.get("type_name", template.get("type_name"))
        label = self.labels.get((rules.get("ui_name") or "Name:" + code).casefold())
        name = template.get("name") or label or rules.get("name") or code
        category = rules.get("category") or seen.get("category")
        summary = template.get("summary") or CATEGORIES.get(category, "尚无用途说明")
        aliases = list(template.get("aliases", []))
        for extra in (label, rules.get("name")):
            if extra and extra != name and extra not in aliases:
                aliases.append(extra)
        return {**template, **seen, "type_name": code, "name": name,
                "summary": summary, "aliases": aliases}

    def prepare(self, data, type_rules):
        self.refresh()
        updates = {}
        for row in visible_rows(data):
            code = row.get("type_name")
            if not isinstance(code, str) or not code:
                continue
            key = code.casefold()
            entry = updates.get(key)
            if entry is None:
                entry = self.known.get(key, {"type_name": code}).copy()
                if key in type_rules and "rules" not in entry:
                    entry["rules"] = type_rules[key]
                updates[key] = entry
            for field in ("category", "max_health", "size"):
                if field in row:
                    entry[field] = row[field]
            if "cost" in row:
                entry["last_build_cost"] = row["cost"]
        new = {}
        for key, entry in updates.items():
            if key not in self.known:
                card = self.card(key, entry)
                new[card["type_name"]] = f'{card["name"]} · {card["summary"]}'
        if new:
            data = {"new_types": new, **data}
        if self.warning and not self.warned:
            data = {**data, "knowledge_warning": self.warning}
        return data, updates

    def commit(self, updates):
        self.known.update(updates)
        self.warned = True

    def matches(self, query, exact=False):
        needle = normalize(query)
        for key in self.cards.keys() | self.known.keys():
            card = self.card(key)
            terms = [normalize(t) for t in [card["name"], *card["aliases"]]]
            if needle == normalize(card["type_name"]):
                yield 0, card
            elif needle in terms:
                yield 1, card
            elif not exact and (needle in normalize(card["type_name"]) or any(needle in s for s in terms)):
                yield 2, card
            elif not exact and needle in normalize(card["summary"] + " " + card.get("details", "")):
                yield 3, card

    def search(self, query, limit=6):
        self.refresh()
        hits = sorted(self.matches(query), key=lambda hit: (hit[0], hit[1]["type_name"]))
        return {"event": "knowledge_search", "count": len(hits), "results": [
            {k: card[k] for k in ("type_name", "name", "summary")} for _, card in hits[:limit]]}

    def describe(self, queries):
        self.refresh()
        objects = []
        for query in queries:
            hits = list(self.matches(query, exact=True))
            direct = next((card for rank, card in hits if rank == 0), None)
            if not hits:
                objects.append({"query": query, "status": "unknown"})
            elif direct or len(hits) == 1:
                objects.append(direct or hits[0][1])
            else:
                objects.append({"query": query, "status": "ambiguous",
                                "candidates": sorted(card["type_name"] for _, card in hits)})
        return {"event": "describe_types", "objects": objects}


if __name__ == "__main__":
    book = Knowledge()
    if book.warning:
        sys.exit(book.warning)
    print(f"已载入 {len(book.cards)} 种对象。")
    if len(sys.argv) > 1:
        print(json.dumps(book.describe(sys.argv[1:]), ensure_ascii=False, indent=2))
