"""Veilmist Vale. Bellows, a stitched dorsal ridge and a pair of lace cuffs."""

import math
import sys

from figure import encode
from seed_terrace import COLORS, OUTPUT, eye, oval

PAINT = {
    **COLORS,
    "plum": "572854",
    "berry": "bb3866",
    "rose": "fa988c",
    "steel": "466584",
    "flax": "d9b477",
    "aqua": "34dbcd",
    "slate": "384866",
    "pearl": "edfff9",
    "silver": "accbdf",
    "orchid": "aa81d5",
    "pine": "17554c",
    "jade": "29a893",
    "amber": "f78a23",
}


def sighstep(u, y, z):
    x = abs(u)
    side = int(u > 0)
    # Paired hollow horns flare like the ends of a wind instrument.
    if 0.99 < z < 1.67:
        t = (z - 0.99) / 0.68
        radius = math.hypot(x - 0.188 - 0.47 * t, y - 0.09 + 0.245 * t * t)
        r = 0.077 + 0.135 * t**3
        if radius < r and (radius > r - 0.051 or t < 0.8):
            yield (
                1,
                "gold" if t > 0.9 else "rust" if t > 0.79 or int(t * 7) % 2 else "flax",
            )
    if oval(x - 0.48, y - 0.03, z - 1.04 - (x - 0.48) * 0.48, 0.24, 0.08, 0.104):
        yield 1, "cream" if y > 0.064 else "rust"
    if oval(x, y + 0.144, z - 0.80, 0.426, 0.474, 0.39, 2.4):
        yield 0, "flax" if z > 0.73 else "cream"
    if oval(x, y + 0.61, z - 0.918 - (y + 0.61) * -0.73, 0.112, 0.24, 0.104):
        yield 0, "porcelain" if y < -0.73 else "rust"
    if oval(x - 0.364, y + 0.165, z - 0.81, 0.109, 0.262, 0.23):
        yield 0, "pine" if int((y - z) * 12) % 3 else "jade"
    if oval(x, y - 0.187, z - 0.803, 0.458, 0.33, 0.156):
        yield 0, "jade" if z > 0.81 else "pine"
    if oval(x, y - 0.24, z - 1.055, 0.398, 0.374, 0.296, 2.4):
        yield (
            1,
            "brown"
            if x < 0.084 and z > 1.176
            else "flax"
            if z > 1.163
            else "porcelain",
        )
    if oval(x - 0.194, y - 0.522, z - 1.087, 0.114, 0.081, 0.129):
        yield 1, "rust"
    if c := eye(x - 0.192, y - 0.597, z - 1.085):
        yield 1, c
    if oval(x, y - 0.594, z - 0.99, 0.136, 0.133, 0.094):
        yield 1, "ink" if y > 0.681 else "brown"
    if oval(x, y - 0.514, z - 0.747, 0.084, 0.077, 0.12):
        yield 0, "gold"
    # The ridges move with the compressed leather, not with the soles.
    if 0 < z < 0.68:
        d = math.hypot(x - 0.258, y + 0.015)
        if 0.105 < z and d < 0.137 + 0.069 * math.cos(22 * z) ** 2:
            yield (
                2 + side,
                "gold"
                if z < 0.177 or z > 0.539
                else "brown"
                if d < 0.13
                else "persimmon",
            )
        if oval(x - 0.26, y - 0.036, z - 0.075, 0.213, 0.278, 0.083, 3):
            yield 4 + side, "ink" if z < 0.06 else "rust"


def moonseam(u, y, z):
    x = abs(u)
    side = int(u > 0)
    # Long tapering rudder. The stitches continue past the hinge.
    if -0.97 < y < -0.23:
        t = (-y - 0.23) / 0.74
        h = 0.276 + 0.47 * t * t
        if oval(x, 0, z - h, 0.26 - 0.17 * t, 0.1, 0.204 - 0.108 * t):
            yield 2, "silver" if x < 0.054 and z > h else "slate" if z < h else "night"
        if oval(x - 0.108, y + 0.871, z - 0.70, 0.1, 0.078, 0.28):
            yield 2, "aqua" if z > 0.81 else "blue"
    if oval(x, y + 0.05, z - 0.342, 0.342, 0.574, 0.32):
        yield 0, "porcelain" if z < 0.268 else "night"
    if oval(x, y - 0.39, z - 0.456, 0.417, 0.371, 0.334, 2.4):
        yield 1, "pearl" if z < 0.353 else "blue" if z < 0.405 else "slate"
    if oval(x - 0.235, y - 0.68, z - 0.478, 0.115, 0.088, 0.126):
        yield 1, "blue" if z < 0.43 else "slate"
    if (
        abs(z - 0.48 - (x - 0.23) ** 2 * 2.3) < 0.026
        and 0.148 < x < 0.33
        and 0.724 < y < 0.793
    ):
        yield 6, "glass"
    if c := eye(x - 0.235, y - 0.794, z - 0.49):
        yield 3, c
    if oval(x, y - 0.716, z - 0.395, 0.155, 0.106, 0.086):
        yield 1, "ink" if y > 0.79 else "pearl"
    if oval(x - 0.49, y - 0.242, z - 0.597 - (x - 0.49) * 0.84, 0.214, 0.097, 0.116):
        yield 1, "blue" if z < 0.59 else "silver"
    if oval(x - 0.39, y - 0.044, z - 0.107, 0.186, 0.255, 0.118):
        yield 4 + side, "pool" if y > 0.232 else "sea"
    if oval(x - 0.26, y + 0.277, z - 0.096, 0.134, 0.194, 0.088):
        yield 0, "sea"
    for i in range(7):
        a = -0.345 + 0.135 * i
        h = 0.672 - 0.33 * (a + 0.04) ** 2 if i < 4 else 0.781 - 0.5 * (a - 0.39) ** 2
        if oval(x, y - a, z - h, 0.135, 0.044, 0.064, 3):
            yield 1 if i >= 4 else 0, "pearl" if x < 0.062 else "glass"


def palesleeve(u, y, z):
    x = abs(u)
    side = int(u > 0)
    if oval(x, y + 0.051, z - 0.595, 0.318, 0.324, 0.42):
        yield 0, "plum" if z < 0.61 else "berry"
    if oval(x - 0.142, y - 0.063, z - 0.139, 0.114, 0.205, 0.152):
        yield 0, "plum" if y < 0.18 else "rose"
    if oval(x, y + 0.286, z - 0.536, 0.423, 0.17, 0.465):
        yield 0, "orchid" if x > 0.214 else "plum"
    if oval(x, y - 0.086, z - 1.05, 0.423, 0.346, 0.351, 2.3):
        yield 1, "porcelain" if z > 1.19 or x > 0.354 else "plum"
    if oval(x - 0.276, y + 0.061, z - 1.36 - (x - 0.276) * 0.95, 0.16, 0.111, 0.199):
        yield 1, "rose" if y > 0.01 else "pearl"
    if oval(x - 0.164, y - 0.403, z - 1.055, 0.05, 0.043, 0.084):
        yield 1, "gold" if z < 1.101 else "porcelain"
    if oval(x, y - 0.305, z - 0.783, 0.331, 0.169, 0.11):
        yield 0, "rose" if x > 0.10 else "gold"
    if oval(x, y - 0.437, z - 0.965, 0.057, 0.045, 0.041):
        yield 1, "rose"
    # Cutwork shows the surface under each cuff.
    if 0.197 < z < 0.823:
        t = (0.823 - z) / 0.626
        r = math.hypot(x - 0.409 - 0.114 * t, y - 0.159 - 0.142 * t)
        if r < 0.097 + 0.145 * t and (t < 0.40 or r > 0.029 + 0.126 * t):
            edge = 0.253 + 0.044 * (int((x + y) * 11) % 2)
            if z > edge and (
                t < 0.54 or abs(z - 0.408) > 0.06 or int(x * 13) % 3 or int(y * 13) % 3
            ):
                yield (
                    2 + side,
                    "berry"
                    if t < 0.187
                    else "gold"
                    if z > 0.644
                    else "silver"
                    if z < edge + 0.055
                    else "pearl",
                )


def instrument(u, y, z):
    x = abs(u)
    # Bronze tripod and two mutually exclusive optical surfaces.
    r = math.hypot(x, z - 1.08)
    if abs(y) < 0.09 and 0.38 < r < 0.51:
        yield 0, "gold" if r < 0.424 or r > 0.478 else "brown"
    if abs(y) < 0.039 and r <= 0.389:
        yield 1, "silver" if int((z - u * 0.5) * 8) % 5 else "pearl"
        if x < 0.027 or abs(z - 1.08) < 0.027 or r > 0.335:
            yield 2, "glass"
    if z < 0.714 and (
        (abs(x - (0.69 - z) * 0.61) < 0.058 and abs(y - 0.113) < 0.049)
        or (abs(y + (0.69 - z) * 0.47) < 0.054 and x < 0.052)
    ):
        yield 0, "rust" if z > 0.102 else "gold"
    if z < 0.052:
        if 0.17 < math.hypot(x, y) < 0.293 or oval(
            x - 0.11, y - 0.32, 0, 0.061, 0.076, 0.1
        ):
            yield 3, "flax" if y < 0.234 else "gold"
        if 0.334 < math.hypot(x, y) < 0.437 or abs(x - abs(y)) < 0.043 and x < 0.183:
            yield 4, "glass"
    if x < 0.048 and abs(y) < 0.145 and abs(z - 0.084) < 0.045:
        yield 5, "gold"
    if x < 0.043 and abs(y) < 0.041 and z < 1.41:
        yield 6, "gold"
    if 1.14 < z < 1.46 and abs(y) < 0.046 and 0 < u < 0.514 - (z - 1.14) * 0.57:
        yield 6, "aqua" if z < 1.35 else "pearl"


if __name__ == "__main__":
    for name, paint, count in [
        ("sighstep", sighstep, 6),
        ("moonseam", moonseam, 7),
        ("palesleeve", palesleeve, 4),
        ("surveyglass", instrument, 7),
    ]:
        path = OUTPUT / (name + ".vox")
        data = encode(48, paint, PAINT, count)
        if "--check" in sys.argv:
            if path.read_bytes() != data:
                sys.exit(f"{name} needs a fresh bake")
        else:
            path.write_bytes(data)
        print(name, count, "parts,", len(data), "bytes")
