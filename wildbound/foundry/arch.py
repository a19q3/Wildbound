"""Editable slices of the Broken Arch repair, at Voxygen's 11 voxels/metre."""
from pathlib import Path
from struct import pack
import sys

ROOT = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/sprite/orun"

# Voxygen indices 8..12 are metal, 16+ matte. The top rows run north.
COLORS = {
    "c": (9, "bb693e"), "C": (10, "f9b769"), "t": (11, "50b7ac"),
    "#": (17, "553323"), "a": (18, "855234"), "b": (19, "ae6c3e"),
    "d": (20, "cf9056"), "e": (21, "e7af72"), "s": (22, "604f40"),
    "w": (23, "315964"), "q": (24, "4f8a8a"), "l": (25, "93c5b2"),
}
# One span consists of three side-by-side, independently colliding boards.
FOOT = """
..aa...aa..
..ab...ba..
..ab...ba..
..aa...aa..
..aa...aa..
..ab...ba..
..ab...ba..
..aa...aa..
..aa...aa..
..ab...ba..
..ab...ba..
"""
BRACE = """
..aa...aa..
..ab...ba..
aabbbbbbbba
cccaaaaaccc
..ab...ba..
..ab...ba..
..aa...aa..
cccaaaaaccc
aabbbbbbbba
..ab...ba..
..ab...ba..
"""
RIM = """
baaba#abbab
bbaba#bbaab
ccbbb#bbbcc
ccbba#abbcc
bbbaa#ababb
aaabb#bbaab
abaab#bbaab
ccbab#abbcc
ccbbb#abbcc
bbbba#bbabb
baabb#bbabb
"""
DECK = """
ddbebadbedb
dbddbadbdde
cCcdbaebcCc
ctcdbadbctc
dbbdbaddbdd
ddbbdaebddd
edbbdadbdde
ctcdeadbctc
cCcdbaebcCc
dbbddaddbbd
eddbbadbedd
"""
GROOVE = """
.....ss....
...........
scc.....ccs
sCt.....tCs
sc..w....cs
...wqq.....
s..wqlw..cs
sCt.....tCs
scc.....ccs
.......s...
...ss......
"""
PRINTS = """
...........
....w......
..w..ww....
....wqqw...
..w..wlw...
.....ww....
...........
.......w...
...........
...........
...........
"""
MODELS = {"tread": [FOOT, FOOT, BRACE, RIM, RIM, DECK], "socket": [GROOVE], "track": [PRINTS]}


def chunk(tag, body, children=b""):
    return tag + pack("<II", len(body), len(children)) + body + children


def encode(layers, colors=COLORS):
    palette = bytearray(256 * 4)
    for index, rgb in colors.values():
        palette[index * 4 : index * 4 + 4] = bytes.fromhex(rgb + "ff")
    cells = bytearray()
    for z, layer in enumerate(layers):
        rows = layer.strip().splitlines()
        assert len(rows) == 11 and all(len(row) == 11 for row in rows)
        for y, row in enumerate(reversed(rows)):
            for x, symbol in enumerate(row):
                if symbol != ".":
                    cells.extend((x, y, z, colors[symbol][0] + 1))
    parts = (chunk(b"SIZE", pack("<III", 11, 11, len(layers)))
             + chunk(b"XYZI", pack("<I", len(cells) // 4) + cells)
             + chunk(b"RGBA", palette))
    return b"VOX " + pack("<I", 150) + chunk(b"MAIN", b"", parts)


def write_models(models, colors):
    if sys.argv[1:] not in ([], ["--check"]):
        raise SystemExit(f"usage: {sys.argv[0]} [--check]")
    ROOT.mkdir(parents=True, exist_ok=True)
    for name, layers in models.items():
        path = ROOT / (name + ".vox")
        content = encode(layers, colors)
        if "--check" in sys.argv:
            if path.read_bytes() != content:
                raise SystemExit(f"{path} differs from its editable source")
        else:
            path.write_bytes(content)
        print(f"{name} 11x11x{len(layers)}  {len(content)} bytes")


if __name__ == "__main__":
    write_models(MODELS, COLORS)
