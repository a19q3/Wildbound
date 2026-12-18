"""Spring Cut. Three resonant cups, a clutch and two interchangeable fittings."""
import math
from pathlib import Path
import sys

from figure import encode

DYES = dict(
    pitch="231a32", wood="5a3040", heart="a35436", bark="763935",
    iron="364464", slate="578196", silver="b1cada", verdigris="056b74",
    jade="17beac", water="5aecdb", foam="d4fff4", copper="cd682b",
    gold="f9ac3b", straw="ffe28a", egg="fff1cb", dust="fffbdf",
)


def paint(x, y, z):
    # The working face lies on the negative X side of the west jamb.
    d = 1-x
    a = abs(y)
    if d < .132 and a < .41 and .05 < z < 1.958:
        c = "bark" if (y+.03*math.sin(9*z+3*y)) % .23 < .14 else "heart"
        if z > .9:
            c = "pitch" if a > .335 else "verdigris"
        if .88 < z < .97 or z > 1.886:
            c = "gold" if z % .21 < .11 else "copper"
        yield 0, c
    for i, h in enumerate((1.125, 1.458, 1.79)):
        r = math.hypot(y, z-h)
        if d < .25 and r < .166:
            c = "gold" if r > .105 else "pitch"
            if d < .16 or z < h-.08:
                c = "copper"
            yield 0, c
        if .253 < d < .325 and r < .106:
            yield 1+i, "dust" if r < .064 else "straw"
        if d < .18 and .225 < a < .31 and abs(z-h) < .047:
            yield 0, "straw"
    # A segmented basalt catch basin surrounds the reeds. Three courses
    # of masonry repeat the three knocks and make the waterline legible.
    ring = math.hypot(d-.49, y+.38)
    if .417 < ring < .548 and z < .358:
        arc = math.atan2(y+.38, d-.49)
        course = int(8*z)
        c = ("iron", "slate", "silver")[course]
        if (arc*1.91 + .5*course) % 1 < .083:
            c = "pitch"
        if abs(y+.38) < .065 and d > .86:
            c = "gold" if z % .125 < .042 else "copper"
        yield 0, c
    # A reed cradle sits beneath the dark weep hole.
    r = math.hypot(d-.36, y+.382)
    if r < .33 and .06 < z < .27 and (z < .15 or r > .24):
        yield 0, ("copper", "heart", "gold", "wood")[int(25*z+3*y) % 4]
    if d < .21 and abs(y+.33) < .096 and .736 < z < .872:
        yield 0, "pitch"
    # Splinters follow the grain. Round grit changes colour when the
    # tester reaches the shelf, without wetting a real nursery egg.
    for i in range(5):
        if .22+i*.12 < d < .32+i*.12 and abs(y-.4-.035*i+.16*d) < .037 and z < .062:
            yield 0, "gold" if i % 2 else "copper"
        cy = -.40-.13*i
        depth = .91-.055*i
        if math.hypot(d-depth, y-cy) < .083 and z < .068:
            yield 0, "slate"
        if math.hypot(d-depth, y-cy) < .07 and .068 < z < .12:
            yield 9, "water" if i % 2 else "foam"
    # Falling shell dust, three heights and two separate water trails.
    for i in range(14):
        if abs(d-.306-.027*i) < .023 and abs(y-.24*math.sin(2*i)) < .023 and abs(z-1.81+.069*i) < .028:
            yield 4, "straw" if i % 2 else "dust"
    if abs(d-.25-.23*(.75-z)) < .043 and abs(y+.31) < .046 and .5 < z < .77:
        yield 5, "water" if z < .70 else "foam"
    # A banded iron heel and an ochre diagonal bearing up the lintel.
    if abs(d-.22-.47*(1-z)) < .107 and abs(y-.186) < .13 and .07 < z < 1.033:
        yield 6, "slate" if y < .125 else "iron"
        if z % .33 < .08:
            yield 6, "silver"
    if .097 < y < .304 and .48 < d < .85 and z < .164:
        yield 6, "gold" if z > .09 else "pitch"
    if abs(d-.34-.47*(1-z)) < .053 and abs(y-.186) < .052 and .15 < z < .967:
        yield 6, "straw" if z % .33 < .08 else "copper"
    # A glazed half-pipe leads the test flow around the nest.
    h = z-.615+.402*y
    if -.433 < y < .636 and .132 < d < .429 and abs(h) < .116:
        c = "verdigris" if h < -.03 else "jade"
        if y < -.36 or y > .56 or abs(y-.11) < .042:
            c = "gold" if h > 0 else "copper"
        yield 7, c
    if -.34 < y < .57 and .188 < d < .342 and .113 < h < .172:
        yield 8, "foam" if y % .31 < .066 else "water"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun/warning.vox"
    data = encode(48, paint, DYES, 10)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Spring Cut needs a fresh bake")
    else:
        path.write_bytes(data)
    print("warning", len(data), "bytes")
