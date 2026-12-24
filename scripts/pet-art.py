"""Writes src/lib/petArt.ts from Ella Mobile's pet drawings.

Each friend's resting pose (`happy.svg`) at each stage, from Mobile's
`design_src/pets/<name>/<stage>/`, as the illustrator exported it: a
320 x 420 front view on one shared body, its parts under the `stage` group
whose matrix sizes it for the stage. Kept as written, but for the file's
outer `<svg>` and `<title>`, which the window gives its own.

    python scripts/pet-art.py C:/path/to/ella_mobile
"""

import pathlib
import re
import subprocess
import sys

# Desktop's animal ids (`pets.rs`), by the illustrator's folder names.
FRIENDS = {
    "leopard": "taru",
    "dodo": "pip",
    "lemur": "kiko",
    "polarbear": "nuka",
    "tortoise": "moss",
    "devil": "tilly",
}
STAGES = ["baby", "young", "grown"]
# The faces the window shows besides the resting one, and the parts of a
# pose that can make a face: Tilly's ears turn with hers. Every other part of
# each pose is the resting one's.
FACES = ["excited", "proud"]
FACE_PARTS = ["ears", "brows", "eyes", "mouth"]


def inner(svg: str) -> str:
    body = re.search(r"<svg[^>]*>(.*)</svg>", svg, re.S)
    if body is None:
        raise SystemExit("not an svg")
    text = re.sub(r"\s*<title>.*?</title>", "", body.group(1), flags=re.S)
    return re.sub(r"\n\s*", "", text).strip()


def group(markup: str, gid: str) -> tuple[int, int]:
    """Where the group `gid` is in `markup`, from its `<g` to its `</g>`."""
    start = markup.index(f'<g id="{gid}"')
    depth = 0
    for match in re.finditer(r"<g\b[^>]*?(/?)>|</g>", markup[start:]):
        if match.group(0) == "</g>":
            depth -= 1
        elif match.group(1) != "/":
            depth += 1
        if depth == 0:
            return start, start + match.end()
    raise SystemExit(f"group {gid} is not closed")


def face_of(resting: str, pose: str) -> list[str]:
    """The parts of `pose` that make its face, those that differ from the
    resting pose's, checked: the resting pose with them in place of its own
    is the pose."""
    parts: list[str] = []
    swapped = resting
    for gid in FACE_PARTS:
        # Kiko has no brows: a part neither pose has is no part of its face.
        if f'<g id="{gid}"' not in resting and f'<g id="{gid}"' not in pose:
            continue
        start, end = group(pose, gid)
        at, to = group(swapped, gid)
        if swapped[at:to] == pose[start:end]:
            continue
        parts.append(pose[start:end])
        swapped = swapped[:at] + pose[start:end] + swapped[to:]
    if swapped != pose:
        raise SystemExit("a pose differs from the resting one in more than its face")
    return parts


def escaped(markup: str) -> str:
    return markup.replace("\\", "\\\\").replace("`", "\\`").replace("${", "\\${")


def main() -> None:
    mobile = pathlib.Path(sys.argv[1])
    pets = mobile / "design_src" / "pets"
    commit = subprocess.run(
        ["git", "-C", str(mobile), "log", "-1", "--format=%h", "--", "design_src/pets"],
        capture_output=True, text=True, check=True,
    ).stdout.strip()
    lines = [
        "/**",
        " * The friends' drawings, from Ella Mobile's illustrator files",
        f" * (`design_src/pets/` at {commit}): each friend's resting pose at each",
        " * stage, a 320 x 420 front view standing on (160, 404). Its parts sit",
        " * under the `stage` group, whose matrix draws a baby or young friend",
        " * smaller about its floor; the empty `wear-` groups are where the closet's",
        " * things go.",
        " *",
        " * Written by `scripts/pet-art.py`, not by hand: change the drawings on",
        " * Mobile and write this again.",
        " */",
        "",
        'import type { PetAnimal, PetStage } from "../types";',
        "",
        "export const PET_POSES: Record<PetAnimal, Record<PetStage, string>> = {",
    ]
    faces = [
        "",
        "/** The parts that make each friend's other faces at each stage, its",
        " * brows, eyes and mouth, and Tilly's ears, those that differ from the",
        " * resting pose's, each a whole group to put in place of the resting",
        " * pose's group of its id: every other part is the resting one's. */",
        'export const PET_FACES: Record<PetAnimal, Record<PetStage, Record<"excited" | "proud", string[]>>> = {',
    ]
    for animal, folder in FRIENDS.items():
        lines.append(f"  {animal}: {{")
        faces.append(f"  {animal}: {{")
        for stage in STAGES:
            resting = inner((pets / folder / stage / "happy.svg").read_text(encoding="utf-8"))
            lines.append(f"    {stage}: `{escaped(resting)}`,")
            faces.append(f"    {stage}: {{")
            for face in FACES:
                pose = inner((pets / folder / stage / f"{face}.svg").read_text(encoding="utf-8"))
                parts = ", ".join(f"`{escaped(part)}`" for part in face_of(resting, pose))
                faces.append(f"      {face}: [{parts}],")
            faces.append("    },")
        lines.append("  },")
        faces.append("  },")
    lines.append("};")
    faces.append("};")
    lines.extend(faces)
    out = pathlib.Path(__file__).resolve().parent.parent / "src" / "lib" / "petArt.ts"
    out.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {out} from {commit}")


if __name__ == "__main__":
    main()
