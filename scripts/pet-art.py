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


def inner(svg: str) -> str:
    body = re.search(r"<svg[^>]*>(.*)</svg>", svg, re.S)
    if body is None:
        raise SystemExit("not an svg")
    text = re.sub(r"\s*<title>.*?</title>", "", body.group(1), flags=re.S)
    return re.sub(r"\n\s*", "", text).strip()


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
    for animal, folder in FRIENDS.items():
        lines.append(f"  {animal}: {{")
        for stage in STAGES:
            svg = (pets / folder / stage / "happy.svg").read_text(encoding="utf-8")
            markup = inner(svg).replace("\\", "\\\\").replace("`", "\\`").replace("${", "\\${")
            lines.append(f"    {stage}: `{markup}`,")
        lines.append("  },")
    lines.append("};")
    out = pathlib.Path(__file__).resolve().parent.parent / "src" / "lib" / "petArt.ts"
    out.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {out} from {commit}")


if __name__ == "__main__":
    main()
