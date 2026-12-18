"""Rainstep Terraces. Separate bones for each working surface and each drop."""

import math
import sys
from pathlib import Path

from figure import encode

OUTPUT = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun"
COLORS = {
    "ink": "182239",
    "night": "2f3459",
    "violet": "695788",
    "lilac": "b4a2e2",
    "porcelain": "fff9db",
    "cream": "ffe2a8",
    "brown": "723e35",
    "rust": "b35836",
    "persimmon": "eb743f",
    "apricot": "ffac4c",
    "gold": "ffda57",
    "red": "cc3b3c",
    "sea": "12636d",
    "blue": "2687ae",
    "pool": "46dcf8",
    "glass": "9bfefb",
    "white": "fffefe",
    "moss": "206b45",
    "pea": "70ae48",
    "lime": "bddc56",
    "mint": "93ebbb",
    "pink": "fa9086",
    "soil": "573435",
    "clay": "a56a45",
    "rim": "ce8653",
}


def oval(x, y, z, a, b, c, p=2):
    return abs(x / a) ** p + abs(y / b) ** p + abs(z / c) ** p < 1


def eye(x, y, z):
    if oval(x, y, z, 0.069, 0.04, 0.081, 3):
        return "white" if -0.022 < x < 0.03 and 0.012 < z < 0.07 and y > 0 else "ink"


def thimbleroot(u, y, z):
    x, side = abs(u), int(u > 0)
    # A chestnut husk with a root collar and a shoot bent back by the wind.
    if oval(x, y + 0.07, z - 0.55, 0.356, 0.375, 0.368):
        yield (
            0,
            "cream" if y > 0.08 and x < 0.216 else "rust" if z < 0.57 else "persimmon",
        )
    if oval(x - 0.34, y - 0.063, z - 0.52 + 0.35 * y, 0.094, 0.153, 0.177):
        yield 0, "brown" if z < 0.455 else "apricot"
    if oval(x, y + 0.439, z - 0.64 + 0.47 * (y + 0.439), 0.171, 0.22, 0.166):
        yield 0, "cream" if y < -0.54 else "brown"
    if oval(x, y - 0.173, z - 0.806, 0.373, 0.319, 0.278, 2.6):
        yield 1, "cream" if y > 0.275 and z < 1.02 - x * 0.97 else "persimmon"
    if oval(x - 0.197, y - 0.413, z - 0.816, 0.129, 0.072, 0.137):
        yield 1, "brown"
    if c := eye(x - 0.18, y - 0.478, z - 0.824):
        yield 1, c
    if oval(x, y - 0.469, z - 0.74, 0.144, 0.102, 0.083):
        yield 1, "porcelain"
    if oval(x, y - 0.561, z - 0.78, 0.075, 0.048, 0.045):
        yield 1, "ink"
    if oval(x - 0.348, y - 0.14, z - 0.953 - 0.8 * (x - 0.348), 0.122, 0.101, 0.153):
        yield 1, "pink" if y > 0.192 else "brown"
    if oval(x, y - 0.125, z - 1.057, 0.287, 0.222, 0.098):
        yield 1, "brown" if z < 1.07 else "rust"
    if oval(x - 0.125, y - 0.11, z - 1.207 - 0.42 * x, 0.163, 0.089, 0.063):
        yield 1, "lime" if side else "pea"
    if z > 1.02 and z < 1.25 and math.hypot(x, y - 0.116) < 0.045:
        yield 1, "moss"
    # Convex heels and a concave circular punch under each sole.
    r = math.hypot(x - 0.263, y - 0.024)
    if z < 0.36 and r < 0.243 - 0.19 * z and (z > 0.129 or r > 0.14):
        col = "brown" if z > 0.249 else "apricot" if z > 0.12 else "rust"
        if z < 0.077 or 0.174 < z < 0.219:
            col = "gold"
        if 0.077 < z < 0.174 and y > 0.178 and abs(x - 0.263) < 0.048:
            col = "cream"
        yield 2 + side, col


def dapplelid(u, y, z):
    x = abs(u)
    if oval(x, y + 0.076, z - 0.369, 0.381, 0.412, 0.314):
        yield 0, "mint" if z < 0.355 else "moss"
    if oval(x - 0.354, y + 0.151, z - 0.17, 0.159, 0.243, 0.159):
        yield 0, "pea" if z > 0.145 else "sea"
    if oval(x - 0.214, y - 0.273, z - 0.157, 0.097, 0.105, 0.178):
        yield 0, "moss"
    if oval(x - 0.22, y - 0.362, z - 0.062, 0.147, 0.155, 0.071):
        yield 0, "lime"
    if oval(x, y - 0.254, z - 0.499, 0.387, 0.285, 0.216, 2.7):
        yield 1, "cream" if z < 0.462 else "pea"
    if oval(x - 0.236, y - 0.367, z - 0.651, 0.129, 0.136, 0.152):
        yield 1, "gold" if y > 0.416 else "moss"
    if c := eye(x - 0.236, y - 0.478, z - 0.66):
        yield 1, c
    if x < 0.175 and 0.501 < y < 0.55 and abs(z - 0.473 - 0.47 * x * x) < 0.023:
        yield 1, "sea"
    if oval(x - 0.079, y - 0.533, z - 0.55, 0.033, 0.025, 0.024):
        yield 1, "ink"
    # Two hinged petioles. The umbrella travels out over the bell.
    if math.hypot(u, y + 0.113) < 0.071 and 0.58 < z < 1.465:
        yield 2, "cream" if z > 1.34 else "moss"
        yield 3, "apricot" if z > 1.336 else "pea"
    r = math.hypot(x, y)
    a = math.atan2(y, u)
    top = 1.305 - 0.43 * r * r + 0.018 * math.cos(10 * a)
    if r < 0.806 + 0.067 * math.cos(10 * a) and top - 0.114 < z < top:
        c = "rust" if z < top - 0.074 else "red" if r < 0.54 else "persimmon"
        if r > 0.719 + 0.068 * math.cos(10 * a):
            c = "gold"
        if any(
            math.hypot(u - 0.508 * math.cos(b), y - 0.508 * math.sin(b)) < 0.107
            for b in [i * math.tau / 8 for i in range(8)]
        ):
            c = "porcelain"
        if r < 0.20:
            c = "apricot"
        yield 4, c
    if oval(x, y, z - 1.285, 0.10, 0.10, 0.086):
        yield 4, "gold"


def beadwalker(u, y, z):
    x, side = abs(u), int(u > 0)
    if oval(x, y + 0.136, z - 0.608, 0.263, 0.464, 0.235):
        yield 0, "lilac" if z < 0.51 else "violet" if y < -0.27 else "night"
    if oval(x, y + 0.574, z - 0.69 + 0.87 * (y + 0.574), 0.101, 0.238, 0.086):
        yield 0, "pool" if y < -0.68 else "sea"
    if oval(x, y - 0.297, z - 0.717, 0.302, 0.28, 0.241, 2.45):
        yield 1, "porcelain" if z < 0.661 else "sea" if z > 0.878 else "ink"
    if oval(x - 0.136, y - 0.548, z - 0.76, 0.064, 0.041, 0.087):
        yield 1, "white" if z > 0.81 else "gold"
    if oval(x, y - 0.554, z - 0.642, 0.049, 0.113, 0.046):
        yield 1, "apricot"
    if (
        0.848 < z < 1.196
        and math.hypot(x - 0.102 - 0.59 * (z - 0.85), y - 0.22 + 0.4 * (z - 0.85))
        < 0.033
    ):
        yield 1, "sea"
    if oval(x - 0.29, y - 0.099, z - 1.196, 0.077, 0.064, 0.096):
        yield 1, "white" if z > 1.22 else "pool"
    for i, sy in enumerate([1, -1]):
        limb = side + 2 * i
        yy = y - sy * 0.34
        if oval(
            x - 0.385, yy, z - 0.47 + 0.36 * (x - 0.385), 0.239, 0.064, 0.06
        ) or oval(x - 0.563, yy, z - 0.268, 0.05, 0.052, 0.209):
            yield 2 + limb, "night"
        if oval(x - 0.562, yy - 0.024, z - 0.062, 0.087, 0.159, 0.063):
            yield 2 + limb, "sea"
        if oval(x - 0.562, yy, z - 0.236, 0.102, 0.104, 0.112):
            yield 2 + limb, "lilac" if z > 0.261 else "blue"
        if oval(x - 0.562, yy, z - 0.221, 0.157, 0.157, 0.163):
            c = "blue" if z < 0.153 else "pool" if z < 0.292 else "glass"
            if yy > 0.075 and 0.25 < z < 0.337 and abs(x - 0.519) < 0.059:
                c = "white"
            yield 6 + limb, c


def print_and_drop(x, y, z):
    r = math.hypot(x, y)
    if z < 0.11 and r < 0.439:
        yield 0, "rim" if r > 0.32 else "clay" if r > 0.24 else "soil"
    if 0.11 < z < 0.46 and r < 0.055:
        yield 1, "moss"
    if oval(abs(x) - 0.153, y, z - 0.181 - 0.52 * abs(x), 0.19, 0.091, 0.072):
        yield 1, "lime" if x > 0 else "pea"
    if oval(x, y, z - 0.511, 0.116, 0.119, 0.161):
        yield 2, "apricot" if z < 0.56 else "gold"
        yield 3, "violet" if z < 0.56 else "lilac"
    if oval(x, y, z - 0.124, 0.138, 0.134, 0.13) or oval(
        x, y, z - 0.24, 0.059, 0.059, 0.075
    ):
        yield 4, "white" if z > 0.202 else "glass" if z > 0.104 else "blue"
    if z < 0.043 and 0.275 < r < 0.393:
        yield 5, "sea" if r > 0.326 else "glass"


if __name__ == "__main__":
    for name, paint, count in [
        ("thimbleroot", thimbleroot, 4),
        ("dapplelid", dapplelid, 5),
        ("beadwalker", beadwalker, 10),
        ("seedtrack", print_and_drop, 6),
    ]:
        path = OUTPUT / (name + ".vox")
        data = encode(48, paint, COLORS, count)
        if "--check" in sys.argv:
            if path.read_bytes() != data:
                sys.exit(f"{name} needs a fresh bake")
        else:
            path.write_bytes(data)
        print(name, count, "parts,", len(data), "bytes")
