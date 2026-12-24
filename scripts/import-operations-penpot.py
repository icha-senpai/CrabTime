"""Import the Horizon Operations or Welcome frame as GPUI layers and original media."""

import argparse
import json
import math
from pathlib import Path
import re
from zipfile import ZipFile


FRAME = "NOVA.os - Operations Redesign"
HOME = "Horizon.os - Home"
PATH_TOKEN = re.compile(r"[MLCZ]|[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?")


def number(value):
    value = float(value)
    if not math.isfinite(value):
        raise ValueError("Non-finite Penpot coordinate")
    return round(value, 5) or 0


def rect(node):
    return [number(node.get(key) or 0) for key in ("x", "y", "width", "height")]


def ink(color, opacity=1):
    if not re.fullmatch(r"#[\da-fA-F]{6}", color):
        raise ValueError(f"Unexpected Penpot color: {color}")
    return [int(color[1:], 16), number(opacity)]


def path_commands(content, x, y):
    """Penpot v1 exports absolute M/L/C/Z segments for these vector leaves."""
    tokens = PATH_TOKEN.findall(content)
    if "".join(tokens) != re.sub(r"[\s,]", "", content):
        raise ValueError("Unsupported vector syntax")
    commands = []
    next_token = iter(tokens)
    def coordinate(origin):
        token = next(next_token, None)
        if token is None or token in "MLCZ":
            raise ValueError("Incomplete path segment")
        return number(float(token) - origin)

    for verb in next_token:
        match verb:
            case "M" | "L":
                points = [coordinate(origin) for origin in (x, y)]
                commands.append({"move" if verb == "M" else "line": points})
            case "C":
                commands.append({"cubic": [
                    coordinate(origin) for origin in (x, y) * 3
                ]})
            case "Z":
                commands.append("close")
            case _:
                raise ValueError(f"Expected an explicit path command, got {verb}")
    return commands


class Importer:
    def __init__(self, archive, home=False):
        self.archive = archive
        self.home = home
        manifest = self.read("manifest.json")
        if (manifest["type"], manifest["version"]) != ("penpot/export-files", 1):
            raise ValueError("Expected a Penpot version 1 export")
        self.nodes = {}
        self.media = {}
        self.images = {}
        for entry in archive.namelist():
            if not entry.endswith(".json"):
                continue
            if "/pages/" in entry:
                node = self.read(entry)
                if "type" in node:
                    self.nodes[node["id"]] = node
            elif "/media/" in entry:
                media = self.read(entry)
                self.media[media["id"]] = media

    def read(self, entry):
        return json.loads(self.archive.read(entry))

    def paint(self, paint, prop):
        opacity = paint.get(prop + "Opacity", 1)
        if image := paint.get("fillImage"):
            key = image["id"]
            if opacity != 1 or image["mtype"] != "image/webp":
                raise ValueError("Expected an opaque WebP image fill")
            if key not in self.images:
                media = self.media[key]
                data = self.archive.read(f"objects/{media['mediaId']}.webp")
                # Both frames use the same logo and wordmark. Keep one media
                # table in the GPUI renderer, with slot 2 for Operations art.
                index = len(self.images)
                if self.home and index >= 2:
                    index += 1
                self.images[key] = (index, data)
            return {"image": self.images[key][0]}
        if gradient := paint.get(prop + "ColorGradient"):
            kind = gradient["type"]
            if kind not in ("linear", "radial"):
                raise ValueError(f"Unsupported paint: {kind}")
            start = [number(gradient[k]) for k in ("startX", "startY")]
            end = [number(gradient[k]) for k in ("endX", "endY")]
            if kind == "linear" and abs(start[0] - end[0]) < 0.004:
                end[0] = start[0]  # Near-vertical wash on the squad banner.
            if kind == "linear" and sum(a != b for a, b in zip(start, end)) != 1:
                raise ValueError("Only axial linear gradients are used in this frame")
            return {kind: {
                "start": start,
                "end": end,
                "stops": [
                    [number(stop["offset"]), ink(stop["color"], stop["opacity"] * opacity)]
                    for stop in sorted(gradient["stops"], key=lambda stop: stop["offset"])
                ],
            }}
        return {"solid": ink(paint[prop + "Color"], opacity)}

    def text(self, run, x, y):
        if any(run.get(k) != expected for k, expected in [
            ("fontStyle", "normal"), ("textDecoration", "none"), ("direction", "ltr"),
            ("textTransform", "none"),
        ]):
            raise ValueError("Unsupported text style in position data")
        color, = run["fills"]
        color = self.paint(color, "fill")["solid"]
        family = run["fontFamily"].strip('"')
        weight = int(run["fontWeight"])
        if (family, weight) not in {
            ("Barlow Condensed", 400), ("Barlow Condensed", 500), ("Barlow Condensed", 600),
            ("Barlow Condensed", 700), ("Share Tech Mono", 400),
        } or "\n" in run["text"]:
            raise ValueError("Missing font or an unresolved line break")
        return {
            "text": run["text"], "family": family, "weight": weight, "ink": color,
            "size": number(run["fontSize"].removesuffix("px")),
            # Penpot's y is the bottom of the positioned font box, not its baseline.
            "box": [number(run["x"] - x), number(run["y"] - y),
                    number(run["width"]), number(run["height"])],
        }

    def layer(self, node):
        kind = node["type"]
        if kind not in ("frame", "group", "path", "rect", "text"):
            raise ValueError(f"Unsupported layer: {kind}")
        if (node.get("blendMode", "normal") != "normal" or node.get("blur")
                or node.get("opacity", 1) != 1 or node.get("flipX") or node.get("flipY")):
            raise ValueError(f"Unmapped layer effect: {node['name']}")
        transformed = any(node["transform"][k] != val for k, val in zip("abcdef", (1, 0, 0, 1, 0, 0)))
        bounds = rect(node.get("selrect", node) if kind in ("path", "group") or transformed else node)
        x, y, width, height = bounds
        out = {"id": node["id"], "name": node["name"], "bounds": bounds}
        children = [self.nodes[id] for id in node.get("shapes", []) if not self.nodes[id].get("hidden")]
        if node.get("maskedGroup"):
            # This frame uses one alpha-masked pair of faint guide lines. Fail
            # rather than silently flatten a more complex mask into artwork.
            mask, guide = children
            if mask["type"] == "frame":
                # The welcome footer and recruiting badge have a solid
                # trapezoid behind inset content, with no intersecting text.
                vector, = mask["shapes"]
                (paint,) = guide["fills"]
                out["path"] = path_commands(self.nodes[vector]["content"], x, y)
                out["fills"] = [self.paint(paint, "fill")]
                out["children"] = [self.layer(self.nodes[k]) for k in guide["shapes"]]
                return out
            if (rect(mask) != rect(guide) or mask["type"] != "rect" or guide["type"] != "rect"
                    or mask.get("r1") or guide.get("r1") or mask["strokes"] or guide["strokes"]):
                raise ValueError("Expected the original Operations guide mask")
            out["mask"] = self.paint(mask["fills"][0], "fill")["radial"]
            out["fills"] = [self.paint(fill, "fill") for fill in reversed(guide["fills"])]
            for paint in out["fills"]:
                gradient = paint["linear"]
                axis = 0 if gradient["start"][0] != gradient["end"][0] else 1
                (start, _), (end, transparent) = gradient["stops"]
                if (start != end or transparent[1] != 0 or not 0 < start < 1
                        or gradient["start"][axis] != 0 or gradient["end"][axis] != 1):
                    raise ValueError("Expected the guide's axial hard stop")
            return out
        if kind == "text":
            out["text"] = [self.text(run, x, y) for run in node["positionData"]]
            return out
        if kind == "path":
            if node.get("svgAttrs", {}).get("fillRule", "nonzero") != "nonzero" or node["strokes"]:
                raise ValueError("Unexpected vector fill rule or stroke")
            out["path"] = path_commands(node["content"], x, y)
        elif transformed:
            if kind != "rect" or node["strokes"] or node.get("r1"):
                raise ValueError("Only the two sheared chrome dividers should have transforms")
            out["path"] = [
                {"move" if index == 0 else "line": [number(p["x"] - x), number(p["y"] - y)]}
                for index, p in enumerate(node["points"])
            ] + ["close"]
        radius = node.get("r1") or 0
        if any((node.get(f"r{k}") or 0) != radius for k in range(2, 5)):
            raise ValueError("Unequal corner radii are not used in this frame")
        if radius:
            out["radius"] = number(min(radius, width / 2, height / 2))
        if node.get("showContent") is False:
            out["clip"] = True
        if node.get("fills"):
            out["fills"] = [self.paint(fill, "fill") for fill in reversed(node["fills"])]
        if node.get("strokes"):
            out["strokes"] = []
            for stroke in reversed(node["strokes"]):
                if (stroke["strokeStyle"], stroke["strokeAlignment"]) != ("solid", "inner"):
                    raise ValueError("Unexpected border style/alignment")
                out["strokes"].append({
                    "width": number(stroke["strokeWidth"]), "paint": self.paint(stroke, "stroke"),
                })
        for shadow in reversed(node.get("shadow") or []):
            if shadow.get("hidden"):
                continue
            if node["name"] == "Squadron 42 emblem" and shadow["style"] == "drop-shadow":
                out["shadow"] = [shadow["offsetY"], shadow["blur"],
                                 ink(shadow["color"]["color"], shadow["color"]["opacity"])]
                continue
            if shadow["style"] != "drop-shadow" or shadow["blur"] or shadow["offsetX"] or shadow["offsetY"]:
                raise ValueError("Expected an outline-like shadow")
            out.setdefault("rings", []).append({
                "width": number(shadow["spread"]),
                "ink": ink(shadow["color"]["color"], shadow["color"]["opacity"]),
            })
        if children:
            out["children"] = [self.layer(child) for child in children]
        return out

    def import_frame(self):
        home = self.home
        name = HOME if home else FRAME
        frame, = [node for node in self.nodes.values() if node["name"] == name]
        root = self.layer(frame)
        if root["bounds"][2:] != [1920, 924 if home else 1178] or len(self.images) != (5 if home else 3):
            raise ValueError(f"{name} dimensions or image inventory changed")
        return root


def layer_json(layer, depth=0):
    """One JSON record per layer, indented to expose the original nesting."""
    body = json.dumps({k: v for k, v in layer.items() if k != "children"}, ensure_ascii=False)
    if not (children := layer.get("children")):
        return body
    indent = "  " * depth
    child_indent = indent + "  "
    return (body[:-1] + ', "children": [\n' + child_indent
            + (",\n" + child_indent).join(layer_json(child, depth + 1) for child in children)
            + "\n" + indent + "]}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("export", type=Path)
    parser.add_argument("--home", action="store_true", help="Import Horizon Welcome.penpot")
    parser.add_argument("--output-dir", required=True, type=Path)
    args = parser.parse_args()
    with ZipFile(args.export) as archive:
        importer = Importer(archive, args.home)
        root = importer.import_frame()
    prefix = "welcome" if args.home else "operations"
    args.output_dir.mkdir(parents=True, exist_ok=True)
    (args.output_dir / f"{prefix}-layers.json").write_text(
        layer_json(root) + "\n", encoding="utf-8", newline="\n",
    )
    for index, data in importer.images.values():
        if args.home and index < 2:
            if (args.output_dir / f"operations-media-{index}.webp").read_bytes() != data:
                raise ValueError("Welcome and Operations branding no longer match")
            continue
        (args.output_dir / f"{prefix}-media-{index}.webp").write_bytes(data)


if __name__ == "__main__":
    main()
