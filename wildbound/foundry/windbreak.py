"""A reed blind with pivoting slats and two pollen rosettes."""
import math
import sys
from pathlib import Path
from figure import encode

DYES = dict(clay="ad482b", edge="f4ac53", dark="563438", bark="864124",
            teal="0a696e", mint="3ac6a1", cream="fff2bd", honey="ffa632",
            plum="983e99", lilac="fd99fc", gold="ffdf5c")


def paint(x, y, z):
    a, b = abs(x), abs(y)
    if (abs(a-.79) < .095 and b < .1 and z < 1.08) or (a < .82 and b < .07 and
            (abs(z-.27) < .07 or abs(z-.92) < .07)):
        yield 0, "edge" if .91 < z < .98 or .23 < z < .28 else "bark"
    if abs(a-.79) < .158 and b < .169 and z < .165:
        yield 0, "teal" if z < .127 else "mint"
    if abs(a-.79) < .12 and b < .12 and 1.04 < z < 1.2:
        yield 0, "cream" if z > 1.14 else "clay"
    # Five panels pivot around their own dowels.
    if a < .134 and b < .043 and .315 < z < .883:
        for panel in range(1, 6):
            yield panel, "edge" if a > .105 else "mint" if int(z*20)%3 == 0 else "teal"
    h = z-.64
    r = math.hypot(a-.79, h)
    angle = math.atan2(h, a-.79)
    if r < .26 and .09 < b < .172:
        yield 0, "edge" if r > .213 else "dark"
    if r < .165+.053*math.cos(angle*6) and .17 < b < .23:
        yield 6 + 2*(x > 0), "cream" if r < .09 else "honey"
        yield 7 + 2*(x > 0), "lilac" if r < .09 else "plum"
    if a < .68 and b < .035 and abs(z-.58-.15*math.sin(x*10)) < .047:
        yield 10, "gold"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2]/"assets/voxygen/voxel/orun/windbreak.vox"
    data = encode(48, paint, DYES, 11)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Rebake the reed blind")
    else:
        path.write_bytes(data)
