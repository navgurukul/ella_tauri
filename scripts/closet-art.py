"""Writes src/lib/closetArt.ts from Ella Mobile's closet drawings.

What a pet can wear, drawn where it sits on the pets' shared body in the
grown pet's 320 x 420 box, so one drawing fits every friend at every stage:

- the islands' souvenirs, the illustrator's own, from Mobile's
  `design_src/rewards/souvenir-<island>.svg` (`front`, and `back` for the
  part behind the pet) and `souvenir-<island>-icon.svg`, the closet tile's;
- the rest, Mobile's stand-ins until the illustrator draws them, written
  into SVG from `app/lib/widgets/pets/closet_art.dart` shape for shape, and
  moved onto the illustrator's rig as its `_refits` move them.

Each thing's tile shows all of it fitted to its square, as Mobile's
`ThingIcon` does: so each comes with the box its shapes take up.

    python scripts/closet-art.py C:/path/to/ella_mobile
"""

import pathlib
import re
import subprocess
import sys
from xml.etree import ElementTree as ET

SVG = "{http://www.w3.org/2000/svg}"

# The islands' souvenirs, by the files' names, as Mobile's
# `tool/reward_drawings.py` lists them, with the slot each is worn in.
SOUVENIRS = {
    "pompom": ("iceland", "head"),
    "goggles": ("greenland", "face"),
    "foamcrown": ("manhattan", "head"),
    "binoculars": ("galapagos", "neck"),
    "lei": ("hawaii", "neck"),
    "woolscarf": ("new-zealand", "neck"),
    "crane": ("japan", "head"),
    "merlionhat": ("singapore", "head"),
}

# The stand-ins, with their slots, as `ClosetArt._slots` has them.
STAND_INS = {
    "tea": "head",
    "snorkel": "face",
    "trochetia": "head",
    "lemurscarf": "neck",
    "boater": "head",
    "flame": "head",
    "moon": "head",
    "bowtie": "neck",
    "cap": "head",
    "glasses": "face",
    "whaleshark": "head",
    "chefhat": "head",
    "shellcrown": "head",
}

# `ClosetArt._refits`: each slot's things move from where the slot was on
# the first rig to its anchor on the illustrator's, grown by the scale.
REFITS = {
    "head": ((160, 115), (160, 150), 1.0),
    "face": ((160, 203), (160, 218), 1.0),
    "neck": ((160, 272), (160, 290), 1.3),
}


# ------------------------------------------------------------ path bounds


def path_points(d: str) -> list[tuple[float, float]]:
    """Every point a path's data names, ends and control points alike, as
    Flutter's `Path.getBounds` takes them in."""
    tokens = re.findall(r"[A-Za-z]|-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?", d)
    points: list[tuple[float, float]] = []
    x = y = 0.0
    start = (0.0, 0.0)
    command = ""
    i = 0

    def take(n: int) -> list[float]:
        nonlocal i
        values = [float(v) for v in tokens[i : i + n]]
        i += n
        return values

    while i < len(tokens):
        if tokens[i].isalpha():
            command = tokens[i]
            i += 1
            if command in "Zz":
                x, y = start
                continue
        relative = command.islower()
        upper = command.upper()
        if upper == "M" or upper == "L":
            dx, dy = take(2)
            x, y = (x + dx, y + dy) if relative else (dx, dy)
            if upper == "M":
                start = (x, y)
                command = "l" if relative else "L"
            points.append((x, y))
        elif upper == "H":
            (v,) = take(1)
            x = x + v if relative else v
            points.append((x, y))
        elif upper == "V":
            (v,) = take(1)
            y = y + v if relative else v
            points.append((x, y))
        elif upper in "QC":
            values = take(4 if upper == "Q" else 6)
            pairs = [(values[k], values[k + 1]) for k in range(0, len(values), 2)]
            if relative:
                pairs = [(x + px, y + py) for px, py in pairs]
            points.extend(pairs)
            x, y = pairs[-1]
        else:
            raise SystemExit(f"a path command the script doesn't know: {command}")
    return points


Box = tuple[float, float, float, float]

# A shape of a stand-in: its SVG path, how it is drawn (`plain`, `cut` or
# `clip:<d>`), its colour as Dart's ARGB, and its box.
Shape = tuple[str, str, int, Box]

# A thing as the module writes it: id, slot, back, front, tile and box.
Thing = tuple[str, str, str, str, str, Box]


def bounds(points: list[tuple[float, float]]) -> Box:
    xs = [p[0] for p in points]
    ys = [p[1] for p in points]
    return (min(xs), min(ys), max(xs), max(ys))


def union(boxes: list[Box]) -> Box:
    return (
        min(b[0] for b in boxes),
        min(b[1] for b in boxes),
        max(b[2] for b in boxes),
        max(b[3] for b in boxes),
    )


def meet(a: Box, b: Box) -> Box:
    return (max(a[0], b[0]), max(a[1], b[1]), min(a[2], b[2]), min(a[3], b[3]))


def moved(box: Box, scale: float, dx: float, dy: float) -> Box:
    return (box[0] * scale + dx, box[1] * scale + dy, box[2] * scale + dx, box[3] * scale + dy)


def num(value: float) -> str:
    text = f"{value:.3f}".rstrip("0").rstrip(".")
    return "0" if text == "-0" else text


# ------------------------------------------------- the stand-ins, from Dart


def colour(argb: int) -> str:
    """A Dart `Color` as SVG fill attributes."""
    alpha = (argb >> 24) & 0xFF
    fill = f'fill="#{argb & 0xFFFFFF:06X}"'
    if alpha != 0xFF:
        fill += f' fill-opacity="{num(alpha / 255)}"'
    return fill


def circle_d(x: float, y: float, r: float) -> str:
    return (
        f"M{num(x - r)} {num(y)} A{num(r)} {num(r)} 0 1 0 {num(x + r)} {num(y)} "
        f"A{num(r)} {num(r)} 0 1 0 {num(x - r)} {num(y)} Z"
    )


class Dart:
    """Reads `closet_art.dart`'s `_art` table: the few shapes it is made of."""

    def __init__(self, source: str):
        self.colours = {
            name: int(value, 16)
            for name, value in re.findall(r"static const (_\w+) = Color\(0x([0-9A-Fa-f]{8})\);", source)
        }
        self.paths = {
            name: self.joined(body)
            for name, body in re.findall(r"static final (_\w+) = parseSvgPath\(\s*((?:'[^']*'\s*)+),?\s*\);", source)
        }
        table = source[source.index("static final _art = <String, ClosetArt>{") :]
        self.tokens = re.findall(
            r"//[^\n]*|'[^']*'|0x[0-9A-Fa-f]+|-?\d+\.?\d*|[A-Za-z_][\w.]*|[(){}\[\],:]", table
        )
        self.tokens = [t for t in self.tokens if not t.startswith("//")]
        self.i = 0

    @staticmethod
    def joined(body: str) -> str:
        return "".join(re.findall(r"'([^']*)'", body)).strip()

    def peek(self) -> str:
        return self.tokens[self.i]

    def take(self, expected: str | None = None) -> str:
        token = self.tokens[self.i]
        if expected is not None and token != expected:
            raise SystemExit(f"closet_art.dart: {expected!r} expected, {token!r} found")
        self.i += 1
        return token

    def comma(self) -> None:
        if self.peek() == ",":
            self.take(",")

    def string(self) -> str:
        parts: list[str] = []
        while self.peek().startswith("'"):
            parts.append(self.take()[1:-1])
        return "".join(parts).strip()

    def number(self) -> float:
        return float(self.take())

    def colour(self) -> int:
        token = self.take()
        if token == "const":
            self.take("Color")
            self.take("(")
            value = int(self.take(), 16)
            self.take(")")
            return value
        return self.colours[token]

    def path(self) -> tuple[str, str]:
        """A path: what it draws, as SVG, and how. `plain`, `cut` (the
        second path out of the first) or `clip:<d>` (the second cut to the
        first)."""
        token = self.take()
        if token in self.paths:
            return self.paths[token], "plain"
        if token == "parseSvgPath":
            self.take("(")
            d = self.string()
            self.comma()
            self.take(")")
            return d, "plain"
        if token == "Path.combine":
            self.take("(")
            op = self.take()
            self.comma()
            a, _ = self.path()
            self.comma()
            b, _ = self.path()
            self.comma()
            self.take(")")
            if op == "PathOperation.difference":
                return f"{a} {b}", "cut"
            if op == "PathOperation.intersect":
                return b, f"clip:{a}"
        raise SystemExit(f"closet_art.dart: a path the script doesn't know: {token}")

    def args(self, n: int) -> list[float]:
        values: list[float] = []
        for _ in range(n):
            values.append(self.number())
            self.comma()
        return values

    def shape(self, art: list[Shape], names: dict[str, float] | None = None) -> None:
        """One shape in a `front` list, onto `art` as (svg path, how, fill, box)."""
        token = self.take()
        if token == "for":
            # for (final (x, y, radius) in const [(..), ..]) _circle(x, y, radius, colour)
            self.take("(")
            self.take("final")
            self.take("(")
            names_ = [self.take()]
            while self.peek() == ",":
                self.take(",")
                names_.append(self.take())
            self.take(")")
            self.take("in")
            self.take("const")
            self.take("[")
            rows: list[list[float]] = []
            while self.peek() != "]":
                self.take("(")
                rows.append(self.args(len(names_)))
                self.take(")")
                self.comma()
            self.take("]")
            self.take(")")
            start = self.i
            for row in rows:
                self.i = start
                self.shape(art, dict(zip(names_, row)))
            return
        self.take("(")
        def value() -> float:
            token = self.take()
            self.comma()
            return names[token] if names and token in names else float(token)
        if token == "_shape":
            d = self.string()
            self.comma()
            fill = self.colour()
            art.append((d, "plain", fill, bounds(path_points(d))))
        elif token == "_circle":
            x, y, r = value(), value(), value()
            fill = self.colour()
            art.append((circle_d(x, y, r), "plain", fill, (x - r, y - r, x + r, y + r)))
        elif token == "_ring":
            x, y, outer, inner = value(), value(), value(), value()
            fill = self.colour()
            d = f"{circle_d(x, y, outer)} {circle_d(x, y, inner)}"
            art.append((d, "cut", fill, (x - outer, y - outer, x + outer, y + outer)))
        elif token == "_rect":
            l, t, r, b, radius = value(), value(), value(), value(), value()
            fill = self.colour()
            d = (
                f"M{num(l + radius)} {num(t)} H{num(r - radius)} Q{num(r)} {num(t)} {num(r)} {num(t + radius)} "
                f"V{num(b - radius)} Q{num(r)} {num(b)} {num(r - radius)} {num(b)} H{num(l + radius)} "
                f"Q{num(l)} {num(b)} {num(l)} {num(b - radius)} V{num(t + radius)} Q{num(l)} {num(t)} {num(l + radius)} {num(t)} Z"
            )
            art.append((d, "plain", fill, (l, t, r, b)))
        elif token == "PetShape":
            d, how = self.path()
            self.comma()
            fill = self.colour()
            box = bounds(path_points(d))
            if how.startswith("clip:"):
                box = meet(box, bounds(path_points(how[5:])))
            art.append((d, how, fill, box))
        else:
            raise SystemExit(f"closet_art.dart: a shape the script doesn't know: {token}")
        self.comma()
        self.take(")")
        self.comma()

    def table(self) -> dict[str, list[Shape]]:
        """Every stand-in's `front`, by id."""
        self.take("static")
        self.take("final")
        self.take("_art")
        while self.take() != "{":
            pass
        art: dict[str, list[Shape]] = {}
        while self.peek() != "}":
            name = self.take()[1:-1]
            self.take(":")
            self.take("ClosetArt")
            self.take("(")
            self.take("front")
            self.take(":")
            self.take("[")
            shapes: list[Shape] = []
            while self.peek() != "]":
                self.shape(shapes)
            self.take("]")
            self.comma()
            self.take(")")
            self.comma()
            art[name] = shapes
        return art


def stand_in(id: str, shapes: list[Shape], slot: str) -> tuple[str, Box]:
    """A stand-in as SVG, moved onto the illustrator's rig, and its box."""
    (fx, fy), (tx, ty), scale = REFITS[slot]
    dx, dy = tx - fx * scale, ty - fy * scale
    parts: list[str] = []
    boxes: list[Box] = []
    for n, (d, how, fill, box) in enumerate(shapes):
        if how == "plain":
            parts.append(f'<path {colour(fill)} d="{d}"/>')
        elif how == "cut":
            parts.append(f'<path {colour(fill)} fill-rule="evenodd" d="{d}"/>')
        else:
            clip = f"thing-{id}-{n}"
            parts.append(
                f'<clipPath id="{clip}"><path d="{how[5:]}"/></clipPath>'
                f'<path {colour(fill)} clip-path="url(#{clip})" d="{d}"/>'
            )
        boxes.append(box)
    matrix = f"matrix({num(scale)} 0 0 {num(scale)} {num(dx)} {num(dy)})"
    return f'<g transform="{matrix}">{"".join(parts)}</g>', moved(union(boxes), scale, dx, dy)


# ------------------------------------------------------ the illustrator's


def groups(file: pathlib.Path) -> dict[str, tuple[str, Box | None]]:
    """A souvenir file's groups, by id: their paths as SVG, and their box."""
    root = ET.parse(file).getroot()
    found: dict[str, tuple[str, Box | None]] = {}
    for group in root.iter(f"{SVG}g"):
        parts: list[str] = []
        points: list[tuple[float, float]] = []
        for path in group.iter(f"{SVG}path"):
            extra = set(path.attrib) - {"fill", "d", "fill-rule"}
            if extra:
                raise SystemExit(f"{file.name}: a path with {extra}, which the script doesn't draw")
            d = " ".join(path.attrib["d"].split())
            rule = f' fill-rule="{path.attrib["fill-rule"]}"' if "fill-rule" in path.attrib else ""
            parts.append(f'<path fill="{path.attrib["fill"]}"{rule} d="{d}"/>')
            points.extend(path_points(d))
        found[group.attrib["id"]] = ("".join(parts), bounds(points) if points else None)
    return found


def box_of(box: Box) -> list[float]:
    return [round(box[0], 3), round(box[1], 3), round(box[2] - box[0], 3), round(box[3] - box[1], 3)]


def ts(text: str) -> str:
    return "`" + text.replace("\\", "\\\\").replace("`", "\\`").replace("${", "\\${") + "`"


def main() -> None:
    mobile = pathlib.Path(sys.argv[1])
    dart = mobile / "app" / "lib" / "widgets" / "pets" / "closet_art.dart"
    rewards = mobile / "design_src" / "rewards"
    commit = subprocess.run(
        ["git", "-C", str(mobile), "rev-parse", "--short=8", "HEAD"], capture_output=True, text=True, check=True
    ).stdout.strip()

    art = Dart(dart.read_text(encoding="utf-8")).table()
    if set(art) != set(STAND_INS):
        raise SystemExit(f"closet_art.dart's stand-ins changed: {sorted(set(art) ^ set(STAND_INS))}")

    things: list[Thing] = []
    for id, slot in STAND_INS.items():
        front, box = stand_in(id, art[id], slot)
        things.append((id, slot, "", front, front, box))
    for id, (island, slot) in SOUVENIRS.items():
        worn = groups(rewards / f"souvenir-{island}.svg")
        icon = groups(rewards / f"souvenir-{island}-icon.svg")
        front, _ = worn["front"]
        back, _ = worn.get("back", ("", None))
        tile = "".join(markup for markup, _ in icon.values())
        box = union([box for _, box in icon.values() if box is not None])
        things.append((id, slot, back, front, tile, box))

    lines = [
        "// Generated by `python scripts/closet-art.py <ella_mobile>` from Ella Mobile's",
        f"// closet drawings at {commit}. Don't change it by hand: run the script again.",
        "",
        "/** What a pet wears, drawn where it sits on the pets' shared body in the",
        " * grown pet's 320 x 420 box, so it fits every friend at every stage:",
        " * `back` goes behind the pet, `front` in its slot's place. Its closet tile",
        " * draws `tile` fitted to `box` (x, y, width, height). */",
        "export interface ThingArt {",
        '  slot: "head" | "face" | "neck";',
        "  back: string;",
        "  front: string;",
        "  tile: string;",
        "  box: [number, number, number, number];",
        "}",
        "",
        "export const THING_ART: Record<string, ThingArt> = {",
    ]
    for id, slot, back, front, tile, box in things:
        lines += [
            f"  {id}: {{",
            f'    slot: "{slot}",',
            f"    back: {ts(back)},",
            f"    front: {ts(front)},",
            f"    tile: {ts(tile)},",
            f"    box: {box_of(box)},",
            "  },",
        ]
    lines += ["};", ""]
    out = pathlib.Path(__file__).resolve().parent.parent / "src" / "lib" / "closetArt.ts"
    out.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print(f"wrote {out} ({len(things)} things)")


if __name__ == "__main__":
    main()
