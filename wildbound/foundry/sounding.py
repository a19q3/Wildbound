"""Old rescue bell, enamel listening head and removable timber heel."""
from math import atan2, hypot, sin
from pathlib import Path
import sys

from figure import encode


DYES = dict(
    pitch="251e29", oak="874028", wood="b86734", cut="fbaa57",
    bronze="81381e", copper="d46a2b", gold="ffb648", edge="ffe493",
    shade="142a33", enamel="186064", teal="24ac9e", glass="a4ffe9",
    clay="d65433", chalk="fff4ca",
)


def paint(x, y, z):
    d = -x
    a = abs(y)
    r = hypot(y, z-1.47)
    # Scalloped backplate and two broad strokes left by an earlier rescue.
    if -.03 < d < .108 and a < .431 and .12 < z < 1.96-.48*a:
        dye = "oak" if (y+.017*sin(11*z)) % .18 < .065 else "wood"
        if z > .89:
            dye = "enamel" if a < .37 else "shade"
        if abs(z-.91) < .047 or abs(z-.163) < .067 or z > 1.89-.48*a:
            dye = "gold" if d > .072 else "bronze"
        if abs(z-1.017) < .028 and .034 < a < .31:
            dye = "chalk"
        yield 0, dye
    # The bare bronze resonator remains visible around the fitted head.
    if .103 < d < .28 and r < .39:
        angle = atan2(y, z-1.47)
        if d < .176 or .26 < r < .35 or r < .094:
            dye = "bronze" if r < .26 else "copper"
            if d > .214:
                dye = "edge" if z > 1.63 or sin(8*angle) > .65 else "gold"
            if r < .094:
                dye = "gold"
            yield 0, dye
    if .253 < d < .392 and r < .224:
        dye = "shade" if r > .17 else "teal"
        if d > .33:
            dye = "glass" if .08 < r < .17 or r < .044 else "enamel"
        yield 1, dye
    # Copper heel, central mortise and rivets. Both states use the same socket.
    if .10 < d < .235 and a < .32 and .31 < z < .78:
        dye = "pitch" if a < .19 and .391 < z < .684 else "bronze"
        if a > .24 or z < .38 or z > .71:
            dye = "edge" if z > .71 or abs(z-.54) < .044 else "copper"
        yield 0, dye
    # The post tilts about its own foot. Keep the grain continuous.
    if abs(x) < .112 and a < .132 and z < .768:
        dye = "wood" if x < -.055 else "oak"
        if (y + .018*sin(z*11) + x) % .146 < .052:
            dye = "cut" if x < -.08 else "wood"
        yield 2, dye
    if abs(x) < .144 and a < .175 and (abs(z-.137) < .056 or abs(z-.627) < .053):
        yield 2, "gold" if x < -.09 and a < .053 else "bronze" if a > .13 else "clay"
    if .55 < d < .947 and a < .237 and z < .12:
        yield 4, "shade" if z < .053 else "copper"
    if .12 < d < .19 and .81 < z < .96 and abs(y) < .24 and (y+.233) % .167 < .071:
        yield 3, "chalk" if z > .84 else "teal"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2]/"assets/voxygen/voxel/orun/sounding.vox"
    data = encode(48, paint, DYES, 5)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Rebake the rescue bell")
    else:
        path.write_bytes(data)
    print("sounding", len(data), "bytes")
