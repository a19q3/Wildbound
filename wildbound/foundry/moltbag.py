"""Moltbag, field 055. Joint-local voxels, nose +Y and ground at chest Z -9."""
from math import ceil, floor
from pathlib import Path
from struct import pack
import sys

from arch import chunk

ROOT = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel"
DYE = {
    "ink": "281f39", "plum": "493150", "aubergine": "72405a", "russet": "a34438",
    "clay": "c85a39", "fox": "ef8540", "amber": "ffb857", "shell": "ffdf9b",
    "rice": "fff4d7", "ochre": "cd8442", "teal": "246167", "jade": "55b99b",
    "mint": "aee9bc", "pink": "e78572",
}


def oval(part, dye, center, radii):
    x, y, z = center
    a, b, c = radii
    for k in range(ceil(z-c), floor(z+c)+1):
        for j in range(ceil(y-b), floor(y+b)+1):
            for i in range(ceil(x-a), floor(x+a)+1):
                if ((i-x)/a)**2 + ((j-y)/b)**2 + ((k-z)/c)**2 <= 1:
                    part[i, j, k] = dye


def face():
    p = {}
    oval(p, "clay", (0, 1, 0), (5, 5, 4.3))
    oval(p, "fox", (0, 2, 1), (4.6, 4, 3.5))
    oval(p, "shell", (0, 4, -1), (4.5, 3, 2.6))
    for side in (-1, 1):
        # Swept ears with a notch and a pale tip.
        for i, width in enumerate((2, 2, 2, 1, 1, 0)):
            x = side * (3 + i//2)
            y = 1 - i//2
            oval(p, "plum" if i < 4 else "shell", (x, y, 3+i), (width+0.3, 1, 0.6))
            if i < 4:
                p[x, y+1, 3+i] = "pink"
        oval(p, "plum", (3*side, 4, 0), (2.1, 2, 2))
        oval(p, "ink", (3*side, 5, 0), (1, 1.25, 1.5))
        for x in (3, 4):
            for z in (-1, 0, 1):
                p[side*x, 6, z] = "ink"
        p[side*3, 6, 1] = "rice"
        p[side*4, 6, -1] = "ochre"
        p[side*4, 5, 1] = "ink"
        for i in range(3):
            p[side*(2+i), 5-i//2, 2] = "amber"
        for i in (4, 5):
            p[side*i, 4, -2] = "rice"
    oval(p, "rice", (0, 6, -1.5), (2.2, 2, 1.5))
    oval(p, "ink", (0, 8, -1), (1.1, 0.8, 0.8))
    for i in range(5):
        p[0, 6-i, min(4, i+1)] = "shell"
    return p


def curl(p, y, z, width):
    # Concentric edge stripes on a thin curled sheet, open towards the tail.
    for i, (dy, dz) in enumerate(((0, 0), (1, 0), (1, 1), (0, 1), (-1, 1),
                                 (-1, 0), (-1, -1), (0, -1), (1, -1), (2, -1))):
        for x in range(-width, width+1):
            p[x, y+dy, z+dz] = ("ochre" if i in (0, 8) else
                                "rice" if abs(x) == width or dz == 1 else "shell")


def trunk():
    p = {}
    oval(p, "shell", (0, 0, -1), (5, 7, 4))
    oval(p, "russet", (0, -1, 0), (6, 7.5, 4.2))
    oval(p, "fox", (0, 3, 1), (5.3, 4.7, 4))
    # A dark saddle of loose skin with a ribbed, flared lip.
    for z, r, dye in ((0, 5, "plum"), (1, 6, "plum"), (2, 6, "teal"),
                      (3, 7, "teal"), (4, 7, "jade"), (5, 6, "mint")):
        oval(p, dye, (0, -3, z), (r, 5, 0.6))
    for s in (-1, 1):
        for y, z in ((-6, 3), (-4, 2), (-2, 2), (0, 3)):
            p[s*(7 if z == 3 else 6), y, z] = "amber"
        for i in range(4):
            p[s*5, 2+i, 1-i] = "rice"
    curl(p, -5, 7, 4)
    curl(p, -2, 8, 5)
    curl(p, 1, 6, 3)
    return p


def paw(hind):
    p = {}
    oval(p, "clay" if hind else "fox", (0, 0, 0), (2, 2.5 if hind else 2, 3))
    oval(p, "plum", (0, 0, -3), (1.5, 1.5, 2))
    oval(p, "ink", (0, 1, -4.5), (1.6, 2.3, 1))
    for x in (-1, 1):
        p[x, 2, -5] = "ochre"
    return p


def plume():
    p = {}
    for i, r in enumerate((2, 2, 2, 2, 2, 2, 1, 1, 1)):
        dye = ("russet", "clay", "clay", "plum", "plum", "fox", "amber", "shell", "rice")[i]
        oval(p, dye, (0, -i, -i//3), (r, 0.7, r))
    return p


def shed():
    p = {}
    for y in range(-5, 6):
        w = min(5, 7-abs(y))
        for x in range(-w, w+1):
            z = (x*x + (y+1)**2)//18
            p[x, y, z] = "jade" if abs(x) == w else ("amber" if (x+y)%4 == 0 else "shell")
    curl(p, -3, 2, 4)
    return p


def encode(p):
    lo = tuple(map(min, zip(*p)))
    size = [max(axis)-low+1 for axis, low in zip(zip(*p), lo)]
    palette = bytearray(1024)
    for index, color in enumerate(DYE.values(), 22):
        palette[4*index:4*index+4] = bytes.fromhex(color + "ff")
    cells = bytearray()
    for at, dye in sorted(p.items()):
        cells.extend(a-b for a, b in zip(at, lo))
        cells.append(23+list(DYE).index(dye))
    body = (chunk(b"SIZE", pack("<III", *size))
            + chunk(b"XYZI", pack("<I", len(p)) + cells) + chunk(b"RGBA", palette))
    return lo, b"VOX " + pack("<I", 150) + chunk(b"MAIN", b"", body)


if __name__ == "__main__":
    if sys.argv[1:] not in ([], ["--check"]):
        raise SystemExit(f"usage: {sys.argv[0]} [--check]")
    dest = ROOT / "npc/moltbag"
    dest.mkdir(parents=True, exist_ok=True)
    for name, cells in dict(head=face(), chest=trunk(), tail=plume(), front=paw(False),
                            back=paw(True), husk=shed()).items():
        origin, data = encode(cells)
        path = dest / (name + ".vox")
        if "--check" in sys.argv:
            if path.read_bytes() != data:
                raise SystemExit(f"stale asset: {path}")
        else:
            path.write_bytes(data)
        print(name, tuple(n-0.5 for n in origin), len(cells))
