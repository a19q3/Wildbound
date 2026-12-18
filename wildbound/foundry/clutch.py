"""Spring Cut wild nursery. Each rigid group has an origin in metres."""
import math
from pathlib import Path
import sys

from figure import encode

DYES = dict(
    pitch="1c1630", bark="713238", russet="b64a26", clay="ee7226", mango="ffab31",
    straw="ffda62", ivory="fff4ce", soot="202039", ore="504762", iron="7c7592",
    sun="fff793", teal="08646b", jade="10ac9b", stream="26ded2", ice="b6fff6",
    fleck="faffff", walnut="40223a", copper="c77828", wheat="dd9c50",
)


def paint(x, y, z):
    a, b = abs(x), abs(y)
    # Two sizes of reed basket. The same pair of eggs transfers between
    # the low timber, the carrier's basket and the permanent roof cradle.
    r = math.hypot(x, y)
    if r < .37+.20*z and z < .22 and (r > .276 or z < .092):
        band = int((z+.027*math.sin(math.atan2(x, y)*13))*26) % 4
        c = ("copper","wheat","mango","straw")[band]
        yield 0, "sun" if z > .17 else c
        if r < .333:
            yield 8, "teal" if z < .132 else "straw"
    for i, cx in enumerate((-.126, .126)):
        q = ((x-cx)/.118)**2+((y-.042*i)/.136)**2
        if q + ((z-.276-.04*i)/.189)**2 < 1:
            c = "ivory" if z > .24 else "straw"
            if (int(z*24)+int(x*48)+int(y*24)*3) % 7 == 0:
                c = "teal" if i else "clay"
            yield 1, c
        if q < 1 and z < .24 + .076*math.sin(42*x+21*y) and (q > .42 or z < .125):
            yield 15, "ivory"
    # A high, split pennant points down at the capstone from the dry path.
    if abs(x-.33) < .052 and abs(y-.29) < .051 and z < 1.41:
        yield 2, "straw" if z > 1.28 else "walnut"
    if -.38 < x < .30 and .87 < z < 1.32 and abs(y-.29+.056*math.sin(x*9)) < .04:
        if x > -.39 + max(0,.2-abs(z-1.11)):
            c = "teal" if abs(z-1.1) < .169 else "straw"
            yield 2, "sun" if abs(x)+abs(z-1.10) < .144 else c
    # An annulus of water rises through the lower bowl. Pale foam traces
    # the moving rim and two reflections slide down the return chute.
    if (x/.55)**2 + (y/.58)**2 < 1 + .075*math.sin(17*x+5*y) and z < .54:
        c = "teal" if z < .35 else "jade" if z < .458 else "stream"
        if z > .476 and (r > .48 or (4*x+1.5*y)%1 < .138):
            c = "ice"
        yield 3, c
    h = z-.827-.266*y
    if -.973 < y < .05 and a < .206 and abs(h) < .108 and (a > .114 or h < 0):
        c = "wheat" if h > .051 else "bark"
        if abs(y+.64) < .048 or abs(y+.15) < .046:
            c = "copper" if h < 0 else "straw"
        yield 4, c
    if abs(y+.767) < .076 and a < .071 and z < .566:
        yield 4, "walnut" if z > .077 else "iron"
    if -.96 < y < .02 and a < .12 and .016 < h < .088:
        yield 5, "stream" if y % .31 < .19 else "ice"
    if a < .082 and b < .067 and z < .70:
        yield 6, "ice" if z % .23 < .084 else "stream"
    # Three shallow chevrons face the central aisle at the living sill.
    if b < .064 and a < .33 and any(abs(z-base-.54*a) < .038 for base in (.204, .444, .684)):
        yield 7, "sun" if z > .668 else "straw"
    # Newly hatched siblings retain the split mask and blunt stone claw.
    # They have different crests, feet and working paws.
    for i in range(2):
        k = 9+i*3
        side = x if i else -x
        if (x/.209)**2+(y/.191)**2+((z-.219)/.204)**2 < 1:
            yield k, "ivory" if y > .104 else "russet"
        if abs(a-.12) < .08 and abs(y-.027) < .149 and z < .095:
            yield k, "ore" if y < .125 else "iron"
        if abs(side+.212) < .076 and abs(y-.083) < .093 and .127 < z < .281:
            yield k, "soot" if z < .205 else "clay"
        if (a/.247)**2.8+(abs(y-.04)/.228)**2.8+(abs(z-.436)/.204)**2.8 < 1:
            c = "clay" if i else "mango"
            if z < .34:
                c = "ivory"
            if y > .13 and abs(z-.418-.18*a) < .078:
                c = "pitch"
            yield k+1, c
        if abs(a-.109) < .04 and .219 < y < .29 and abs(z-.454)<.049:
            yield k+1, "ice"
        if a < .071 and .206 < y < .318 and abs(z-.392)<.048:
            yield k+1, "ore"
        if abs(a-.145-.5*(z-.54)) < .049 and b < .074 and .536 < z < .72+.077*side:
            yield k+1, "ivory" if z > .67 else "russet"
        if abs(side-.223) < .096 and abs(y-.092) < .117 and .077 < z < .315:
            yield k+2, "mango" if z > .251 else "iron" if z < .135 else "soot"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun/clutch.vox"
    data = encode(48, paint, DYES, 16)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Wild nursery needs a fresh bake")
    else:
        path.write_bytes(data)
    print("clutch", len(data), "bytes")
