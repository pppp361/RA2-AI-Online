"""Project one committed player observation into the requested MCP view."""
from collections import Counter, defaultdict
from math import atan2, degrees, sqrt

DETAIL = {"type": "string", "enum": ["summary", "economy", "compact", "full"], "default": "summary"}
COLUMNS = ["id", "x", "y", "health"]
THREAT_RADIUS = 20
THREAT_LIMIT = 64
BLOCK = 12


def pack(rows, *, by_category=True):
    """Keep player-visible IDs. Never use list positions as handles."""
    groups = {}
    for row in rows:
        owner = groups.setdefault(row["owner"], {})
        if by_category:
            owner = owner.setdefault(row["category"], {})
        owner.setdefault(row["type_name"], []).append([row[key] for key in COLUMNS])
    return groups


def nearby(units, contacts, sides):
    """Nearest own building per hostile contact, falling back to own mobile units."""
    bases = [u for u in units if u["category"] == "Structure"]
    buckets = defaultdict(list)
    r = THREAT_RADIUS
    for u in bases or units:
        buckets[u["x"] // r, u["y"] // r].append((u["x"], u["y"], u["id"]))
    for obj in contacts:
        if sides.get(obj["owner"]) != "enemy":
            continue
        x, y = obj["x"], obj["y"]
        # Only the nine surrounding buckets can contain an anchor within r.
        best = min((((x-ax)**2 + (y-ay)**2, aid, ax, ay)
                    for bx in range(x//r-1, x//r+2) for by in range(y//r-1, y//r+2)
                    for ax, ay, aid in buckets.get((bx, by), ())), default=None)
        if best and best[0] <= r*r:
            yield best[0], obj["id"], obj, best[1:]


def threats(hits):
    hits.sort(key=lambda item: item[:2])
    local = hits[:THREAT_LIMIT]
    data = {"radius": THREAT_RADIUS, "count": len(hits), "returned": len(local),
            "truncated": len(hits) > len(local), "columns": COLUMNS,
            "objects": pack((h[2] for h in local), by_category=False)}
    if local:
        d, _, obj, (anchor, x, y) = local[0]
        dx, dy = obj["x"] - x, obj["y"] - y
        # Compass follows map_view's text grid (+x right, +y down).
        compass = ("E", "SE", "S", "SW", "W", "NW", "N", "NE")
        direction = compass[int((degrees(atan2(dy, dx)) + 22.5) // 45) % 8] if d else "here"
        data["nearest"] = {"id": obj["id"], "owner": obj["owner"], "type_name": obj["type_name"],
                           "cell": [obj["x"], obj["y"]], "from_id": anchor,
                           "grid_direction": direction, "distance": round(sqrt(d), 1)}
    return data


def battlefield(units, contacts, sides, hits):
    """Report the densest visible mobile-unit block per owner, without inferring intent."""
    forces = {}
    blocks = defaultdict(Counter)
    for rows in (units, contacts):
        for obj in rows:
            owner = obj["owner"]
            if owner not in forces:
                forces[owner] = {"relation": sides.get(owner, "neutral"), "count": 0, "types": Counter()}
            forces[owner]["count"] += 1
            forces[owner]["types"][obj["type_name"]] += 1
            if obj["category"] != "Structure":
                blocks[owner][obj["x"] // BLOCK, obj["y"] // BLOCK] += 1
    for owner, bins in blocks.items():
        (bx, by), count = bins.most_common(1)[0]
        if count > 1:
            forces[owner]["concentration"] = {"origin": [bx*BLOCK, by*BLOCK], "count": count}
    return {"forces": forces, "block_size": BLOCK, "threats": threats(hits)}


def present(data, players):
    """Shrink the view after type discovery. Preserve the mode of a delayed state reply."""
    players = data.get("players", players)
    if "late_reply" in data:
        data = {**data, "late_reply": present(data["late_reply"], players)}
    obs = data.get("observation")
    if not obs or "detail" not in obs or "units" not in obs or "contacts" not in obs:
        return data
    view = obs.copy()
    units, contacts = view.pop("units"), view.pop("contacts")
    view.update(unit_count=len(units), contact_count=len(contacts))
    if view["detail"] == "compact":
        view.update(columns=COLUMNS, units=pack(units), contacts=pack(contacts))
        fields = ("garrison_capacity", "occupants", "passenger_capacity", "passenger_count", "passenger_load")
        capacity = [{"id": row["id"], **{key: row[key] for key in fields if key in row}}
                    for rows in (units, contacts) for row in rows
                    if "garrison_capacity" in row or "passenger_capacity" in row]
        if capacity:
            view["capacity"] = capacity
    else:
        sides = {p["owner"]: p.get("relation") for p in players}
        if units:
            sides[units[0]["owner"]] = "own"
        hits = nearby(units, contacts, sides)
        if view["detail"] == "economy":
            view.update(unit_counts=Counter(u["type_name"] for u in units),
                        nearby_enemy_count=sum(1 for _ in hits), threat_radius=THREAT_RADIUS)
        else:
            view.update(battlefield=battlefield(units, contacts, sides, list(hits)), units=units)
    return {**data, "observation": view}
