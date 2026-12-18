"""Pelagos fish run. A copper sail, paired oars and a two-joint sculling tail."""
import math
from pathlib import Path
import sys
from figure import encode

COLORS = dict(
    plum="3f2340", night="172339", king="16485c", jade="178582", surf="48dcb7",
    sun="ffce49", cream="fff0cb", copper="d45c26", ember="f98d24", coral="fb5154",
)


def paint(x, y, h):
    u, z = abs(x), h - .47
    side = int(x > 0)
    # A high shoulder narrows to a flexible peduncle.
    s = (y-.15)/.67
    if -1 < s < 1:
        width = .244 * math.sqrt(1-s*s) * (1+.22*s)
        radius = (u/width)**2 + ((z-.025*s)/(width*1.17))**2
        if radius < 1:
            colour = "cream" if z < -.092 else "jade" if z < .09 else "king"
            if abs(z-.06*math.sin(7*y)) < .052:
                colour = "sun" if y > -.14 else "ember"
            if -.15 < y < .43 and z > .12 and (y + .42*u) % .18 < .059:
                colour = "surf"
            if .235 < y - .54*z < .30:
                colour = "copper"
            if y > .73 and z < .025:
                colour = "ember"
            yield 0, colour
    if ((u-.177)/.068)**2 + ((y-.488)/.12)**2 + ((z-.067)/.105)**2 < 1:
        yield 0, "night" if u > .206 else "sun"
    if ((u-.233)/.037)**2 + ((y-.528)/.04)**2 + ((z-.105)/.043)**2 < 1:
        yield 0, "cream"
    if u < .044 and .17 < z < .53 and abs(y+.56*z-.16) < .39-.54*z:
        yield 0, "coral" if z > .42 else "ember" if (y+z) % .14 < .05 else "copper"
    if (u/.118)**2 + ((y+.475)/.241)**2 + (z/.144)**2 < 1:
        yield 1, "sun" if abs(z) < .055 else "king"
    k = (-y-.59)/.36
    if 0 <= k <= 1 and u < .049 and abs(abs(z)-.24*k) < .11*(1.44-k):
        yield 2, "cream" if k > .79 else "coral" if abs(z) > .166 else "ember"
    t = (u-.161)/.306
    if 0 < t < 1 and abs(y-.17+.35*t) < .126*(1-t*t) and abs(z+.064+.093*t) < .035:
        yield 3+side, "sun" if y > .17-.35*t else "copper"


if __name__ == "__main__":
    target = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun/copperfin.vox"
    data = encode(48, paint, COLORS, 5)
    if "--check" in sys.argv:
        if target.read_bytes() != data:
            sys.exit("copperfin needs a fresh bake")
    else:
        target.write_bytes(data)
    print("copperfin", len(data), "bytes")
