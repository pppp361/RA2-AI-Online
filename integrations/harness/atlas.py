"""Static map study. Read only a host selection or a guest's committed invitation."""
from __future__ import annotations

import base64
from collections import Counter
from dataclasses import dataclass
import json
from pathlib import Path
import re
import struct
import subprocess
import threading
import time


TOOLS = ("map_static", "map_static_view", "map_features", "map_preview")
CATEGORIES = ("ore", "gems", "bridges", "neutral_buildings", "starts")
LEGEND = {" ": "outside", ".": "land", "#": "rock, wall or obstruction", "~": "water",
          ":": "road", "=": "bridge", "o": "ore", "g": "gems"}
CELLS = "Order coordinates. Rows increase y, columns increase x. Screen right is +x,-y. Starts are unassigned."


def launcher_module():
    if __package__:
        from . import launcher
    else:
        import launcher
    return launcher


@dataclass(frozen=True)
class Selection:
    sha: str
    name: str
    source: Path
    title: str = ""
    capacity: int = 0

    def __post_init__(self):
        if not isinstance(self.sha, str) or not re.fullmatch("[0-9a-f]{64}", self.sha):
            raise ValueError("Invalid map identity")
        if not isinstance(self.name, str) or not 1 <= len(self.name) <= 512:
            raise ValueError("Missing map name")

    @property
    def folder(self):
        return launcher_module().WORK / "atlas" / self.sha

    def brief(self):
        return {"map_id": self.sha[:16], "map": self.name,
                **({"title": self.title} if self.title else {}),
                **({"capacity": self.capacity} if self.capacity else {})}


def selected():
    work = launcher_module().WORK
    path = work / "selection.json"
    try:
        if not path.is_file() or path.stat().st_size > 8192 or (work / "human" / "active.txt").exists():
            return None
        data = json.loads(path.read_bytes())
        sha = data["sha256"].lower()
        return Selection(sha, data["map"], work / "atlas" / sha / "source.map",
                         str(data.get("title", ""))[:128], int(data.get("capacity", 0)))
    except (AttributeError, KeyError, TypeError, ValueError, OSError):
        return None


def _render(choice):
    """One hidden renderer shared by all seats, outside both game processes."""
    app = launcher_module()
    folder = choice.folder
    try:
        with app.exclusive("atlas/render.lock"):
            if (folder / "map.png").exists() and (folder / "map.json").exists():
                return
            env = app.configure(folder)
            env.pop("RA2_QUICKPLAY_AI_COUNT", None)
            env["VERA20K_HARNESS_ATLAS"] = "1"
            output = folder / "drawing.png"
            output.unlink(missing_ok=True)
            output.with_suffix(".json").unlink(missing_ok=True)
            cmd = [app.GAME, "--map-picture", choice.source, "--sha256", choice.sha, "--area", "view",
                   "--max-size", "1536x1152", "--output", output]
            with (folder / "render.log").open("wb") as log:
                result = subprocess.run(cmd, cwd=folder, env=env, stdin=subprocess.DEVNULL, stdout=log,
                                        stderr=subprocess.STDOUT, creationflags=app.HIDDEN, timeout=145)
            data = output.with_suffix(".json")
            if data.exists() and json.loads(data.read_bytes())["sha256"].lower() == choice.sha:
                data.replace(folder / "map.json")
                if result.returncode == 0 and output.is_file():
                    output.replace(folder / "map.png")
                    return
            (folder / "failed").touch()
    except RuntimeError:
        # Another seat already has the cross-process renderer lock.
        return
    except (OSError, ValueError, KeyError, subprocess.SubprocessError):
        try:
            (folder / "failed").touch()
        except OSError:
            pass


def warm(choice):
    if not choice:
        return
    folder = choice.folder
    if (folder / "map.png").is_file() and (folder / "map.json").is_file():
        return
    failed = folder / "failed"
    try:
        if failed.exists():
            if time.time() - failed.stat().st_mtime < 60:
                return
            failed.unlink(missing_ok=True)
    except OSError:
        return
    threading.Thread(target=_render, args=(choice,), daemon=True).start()


def _groups(rows, symbol):
    points = {(x, y) for y, row in enumerate(rows) for x, c in enumerate(row) if c == symbol}
    groups = []
    while points:
        patch = [points.pop()]
        for x, y in patch:
            for u in range(x - 1, x + 2):
                for v in range(y - 1, y + 2):
                    if (u, v) in points:
                        points.remove((u, v))
                        patch.append((u, v))
        xx, yy = zip(*patch)
        n, mx, my = len(patch), sum(xx)/len(patch), sum(yy)/len(patch)
        center = min(patch, key=lambda p: ((p[0]-mx)**2+(p[1]-my)**2, p))
        groups.append({"cell": list(center), "cells": n, "bounds": [min(xx), min(yy), max(xx), max(yy)]})
    return sorted(groups, key=lambda p: (-p["cells"], p["cell"]))


def _summary(rows, step):
    # Preserve rare features. Otherwise use the most common surface in each block.
    result = []
    width = len(rows[0])
    for y in range(0, len(rows), step):
        line = ""
        for x in range(0, width, step):
            counts = Counter("".join(row[x:x+step] for row in rows[y:y+step]))
            line += next((c for c in "go=:" if c in counts), counts.most_common(1)[0][0])
        result.append(line)
    return result


def describe(choice, data, tool, args):
    width, height = data["size"]
    rows, levels = data["rows"], data["levels"]
    starts = [{"number": s["number"], "cell": s["cell"]} for s in data["starts"]]
    reply = {"event": tool, "static": True, **choice.brief(), "map_size": [width, height], "coordinates": CELLS}
    if tool == "map_preview":
        if not data["picture_safe"]:
            raise ValueError("This scenario contains authored player objects. Use the terrain-only map_static.")
        path = choice.folder / "map.png"
        if path.stat().st_size > 8 * 1024 * 1024:
            raise ValueError("Preview too large. Use map_static.")
        png = path.read_bytes()
        if not png.startswith(b"\x89PNG\r\n\x1a\n"):
            raise ValueError("Invalid preview. Use map_static.")
        w, h = struct.unpack(">II", png[16:24])
        for s, spot in zip(starts, data["starts"]):
            s["pixel"] = [round(px * side / span) for px, side, span in zip(spot["world"], (w, h), data["world_size"])]
        return {**reply, "image_size": [w, h], "starts": starts, "source": "VERA terrain render before play",
                "_png": base64.b64encode(png).decode("ascii")}
    if tool == "map_static_view":
        x, y = args["center"]
        if x >= width or y >= height:
            raise ValueError("Center outside map_size")
        r = args.get("radius", 10)
        left, top, right, bottom = max(0, x-r), max(0, y-r), min(width, x+r+1), min(height, y+r+1)
        return {**reply, "origin": [left, top], "step": 1, "legend": LEGEND,
                "rows": [row[left:right] for row in rows[top:bottom]],
                "elevation": [[ord(c)-33 if c != " " else None for c in row[left:right]]
                              for row in levels[top:bottom]],
                "neutral_buildings": [b for b in data["neutral_buildings"]
                                      if left <= b["cell"][0] < right and top <= b["cell"][1] < bottom]}
    selected_kinds = args.get("kinds", CATEGORIES)
    maximum = args.get("limit", 12 if tool == "map_features" else 5)
    offset = args.get("offset", 0)
    for name, mark in zip(CATEGORIES, "og=--"):
        if name not in selected_kinds:
            continue
        if name == "starts":
            reply[name] = starts
            continue
        groups = data[name] if name == "neutral_buildings" else _groups(rows, mark)
        reply[name] = {"total": len(groups), "items": groups[offset:offset+maximum]}
    if tool == "map_static":
        step = max(1, (max(width, height)+47)//48)
        reply.update(origin=[0, 0], step=step, legend=LEGEND, rows=_summary(rows, step),
                     detail="Approximate overview. Use map_static_view for exact cells and heights. Live state may differ.")
    return reply


def query(choice, tool, args):
    if not choice:
        raise ValueError("Static study unavailable. Wait for a selected map and host permission.")
    try:
        folder = choice.folder
        want = folder / ("map.png" if tool == "map_preview" else "map.json")
        if not want.is_file():
            warm(choice)
            deadline = time.monotonic() + 12
            while not want.is_file() and not (folder / "failed").is_file() and time.monotonic() < deadline:
                time.sleep(0.15)
        if not want.is_file():
            if (folder / "failed").is_file():
                raise ValueError("Map renderer unavailable. Try map_static for terrain, or check the host render.log.")
            return {"event": tool, "preparing": True, **choice.brief(),
                    "next_action": "Retry this tool shortly. Do not delay gameplay if the human has started."}
        data = json.loads((folder / "map.json").read_bytes())
        if data["sha256"].lower() != choice.sha:
            raise ValueError("Map was replaced. Read match_status.")
        return describe(choice, data, tool, args)
    except (OSError, KeyError, TypeError, IndexError, struct.error, ZeroDivisionError) as exc:
        raise ValueError("Static map cannot be read. Check the selected map and retry.") from exc
