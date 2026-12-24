"""Human-readable labels for the admitted lobby and the player's engine power panel."""
import re

# Key by the resolved [Colors] entry. Seat, palette index and house order are independent.
COLORS = {
    "gold": ("黄色", "金色", "金黄色"),
    "darkred": ("红色", "深红色"),
    "darkblue": ("蓝色", "深蓝色"),
    "darkgreen": ("绿色", "深绿色"),
    "orange": ("橙色", "橘色"),
    "darksky": ("浅蓝色", "天蓝色", "青色", "水蓝色", "淡蓝色", "湖蓝色"),
    "purple": ("紫色",),
    "magenta": ("粉色", "粉红色", "粉紫色"),
    "veraburgundy": ("酒红色",), "verarose": ("玫瑰色", "玫红色"),
    "verahotpink": ("亮粉色",), "veraplum": ("梅紫色",),
    "verabrown": ("棕色", "咖啡色"), "veratan": ("棕黄色",),
    "verabronze": ("青铜色",), "veralime": ("黄绿色",),
    "veraolive": ("橄榄色",), "veraneongreen": ("荧光绿色", "荧光绿"),
    "veraforest": ("森林绿色", "森林绿"), "veramint": ("薄荷绿色", "薄荷绿"),
    "veraseagreen": ("海绿色",), "verateal": ("蓝绿色",),
    "veraazure": ("蔚蓝色",), "veraroyalblue": ("宝蓝色",),
    "veranavy": ("藏蓝色",), "verasteelblue": ("钢蓝色",),
    "veraperiwinkle": ("长春花蓝色",), "veraviolet": ("紫罗兰色",),
    "veralavender": ("薰衣草紫色",), "veraorchid": ("兰紫色",),
}
# Match across the whole palette, even for absent players. Never read 蓝色
# inside 浅蓝色 as a request to attack a different house.
COLOR_WORDS = {alias.removesuffix("色"): scheme
               for scheme, aliases in COLORS.items() for alias in aliases}
_WORDS = "|".join(sorted(COLOR_WORDS, key=len, reverse=True))
COLOR_MENTION = re.compile(
    rf"({_WORDS})(?=色|方|家|队|玩家|基地|$|[，。、！？\s])|(?<=[打攻防救守找帮杀灭])({_WORDS})"
)
IDENTITY = ("seat", "owner", "color", "country", "relation")


def identity(player):
    return {key: player[key] for key in IDENTITY if key in player}


class Briefing:
    def __init__(self, labels, players=()):
        self.labels = labels
        self.players = []
        self.by_owner = {}
        self.by_scheme = {}
        for source in players:
            code = source.get("country_code") or ""
            scheme = source.get("color_scheme") or ""
            colors = COLORS.get(scheme.casefold(), (scheme or None,))
            player = {**source, "color": colors[0],
                      "country": labels.get("name:" + code.casefold(), code or None)}
            if len(colors) > 1:
                player["color_aliases"] = list(colors[1:])
            self.players.append(player)
            self.by_owner[player["owner"]] = player
            self.by_scheme.setdefault(scheme.casefold(), []).append(player)

    def for_human(self, relations):
        """One delegated reply has a different viewpoint. The model keeps its own roster."""
        def side(row):
            if row.get("controller") == "human":
                return "own"
            if row.get("relation") == "own":
                return "ally"
            return relations.get(row["owner"], row.get("relation"))
        return Briefing(self.labels, [{**row, "relation": side(row)} for row in self.players])

    def search_owner(self, color=None, seat=None, owner=None):
        """Resolve a precise selector, never the first partial colour match."""
        if color is None and seat is None:
            return owner
        candidates = self.players
        if color is not None:
            key = color.strip().casefold()
            scheme = COLOR_WORDS.get(key.removesuffix("色"), key)
            candidates = self.by_scheme.get(scheme, ())
        hits = {p["owner"] for p in candidates if (seat is None or p["seat"] == seat)
                and (owner is None or p["owner"] == owner)}
        if len(hits) != 1:
            raise ValueError("Color, seat and owner must identify one player. Check players in match_status.")
        return hits.pop()

    def annotate_message(self, message):
        references = {}
        for mention in COLOR_MENTION.finditer(message.get("text") or ""):
            scheme = COLOR_WORDS[mention.group(1) or mention.group(2)]
            for player in self.by_scheme.get(scheme, ()):
                references[player["seat"]] = identity(player)
        if references:
            message["player_refs"] = list(references.values())

    def panel(self, data):
        for field in ("super_weapons", "public_super_timers", "catalog"):
            for row in data.get(field, ()):
                key = row.get("ui_name") or ("Name:" + row["type_name"])
                row["name"] = self.labels.get(key.casefold(), row["type_name"])
                if "remaining_seconds" in row:
                    minutes, seconds = divmod(row["remaining_seconds"], 60)
                    hours, minutes = divmod(minutes, 60)
                    row["countdown"] = (f"{hours}:" if hours else "") + f"{minutes:02}:{seconds:02}"
                if player := self.by_owner.get(row.get("owner")):
                    row.update(identity(player))

    def decorate(self, event):
        if event.get("event") == "super_weapons":
            self.panel(event)
        if (obs := event.get("observation")) is not None:
            self.panel(obs)
            if player := self.by_owner.get(obs.get("house", {}).get("name")):
                obs["house"].update(identity(player))
            # Put actionable data before the potentially long lists of units.
            event["observation"] = {**{k: obs[k] for k in ("tick", "binary_frame", "house",
                                    "super_weapons", "public_super_timers") if k in obs}, **obs}
