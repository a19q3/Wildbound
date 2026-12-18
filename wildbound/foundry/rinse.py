"""The public rinse bench. A brass key, pressure tube and three wax impressions."""
from pathlib import Path
from math import hypot
import sys

from figure import encode

DYES = dict(
    wood="995334", heart="663333", grain="c67a41", bronze="a55427",
    gold="ffbe4e", light="ffed96", dark="193340", glaze="14787a",
    rim="64d1b6", sea="259ecd", foam="befff6", chalk="ffefd5",
    paper="ebb978", red="be442b", violet="9a5898",
)


def paint(x, y, z):
    a, b = abs(x), abs(y)
    if abs(a-.51) < .075 and abs(b-.32) < .075 and z < .64:
        yield 0, "dark" if z < .09 else "gold" if z < .14 else "heart"
    if a < .54 and b < .34 and .12 < z < .42:
        yield 0, "glaze" if .18 < z < .36 else "dark"
    if a < .62 and b < .42 and .43 < z < .58:
        yield 0, "grain" if (int(24*x) + int(9*y)) % 9 == 4 else "wood"
        if a > .56 or b > .36:
            yield 0, "gold" if z > .53 else "bronze"
    # Linen inventory and wax, with raised beads during a successful rinse.
    if -.48 < x < .22 and -.36 < y < -.03 and .58 < z < .63:
        yield 0, "paper" if x < -.41 or x > .17 else "chalk"
        for i, u in enumerate((-.33, -.12, .086)):
            if hypot(x-u, y+.19) < .076:
                yield 0, ("red", "violet", "glaze")[i]
                yield 3, "foam" if x > u else "sea"
    # A turquoise cylinder and a banded horn pointing along the apron.
    if hypot(x-.36, y) < .21 and .55 < z < .927:
        yield 0, "gold" if z < .67 or z > .86 else "glaze"
    r = hypot(y, z-.755)
    if .41 < x < .97 and r < (.145 if x < .86 else .108):
        yield 0, "rim" if x < .61 else "gold" if x < .69 or x > .83 else "bronze"
        if x > .91 and r < .073:
            yield 0, "dark"
    # The sight glass fills from the bottom as pressure builds.
    if abs(x+.46) < .11 and abs(y-.2) < .095 and .54 < z < 1.29:
        if z < .68 or z > 1.17:
            yield 0, "gold" if z > 1.22 else "bronze"
        elif abs(x+.46) > .063 or abs(y-.2) > .068:
            if abs(x+.46) > .06 or y > .2:
                yield 0, "dark" if int(z*24)%3 else "rim"
        else:
            yield 2, "foam" if z > 1.12 else "sea"
    # Five spoons and an empty hook. Their bowls swing after the rotor stops.
    if abs(y-.38)<.044:
        if abs(abs(x)-.54)<.046 and .55<z<1.94 or -.61<x<.61 and 1.84<z<1.94:
            yield 0, "heart" if z<1.89 else "bronze"
        if abs(x-.43)<.026 and 1.74<z<1.89:
            yield 0, "gold"
    if b<.035 and (a<.025 and .11<z<.52 or (x/.068)**2+((z-.084)/.094)**2<1):
        for k in range(5):
            yield k+4, "light" if z>.19 else "foam" if x<0 else "rim"
    # Heavy warded key with an open bow, mounted on the pressure plunger.
    if hypot(x+.12, y-.16) < .144 and .56 < z < .75:
        yield 0, "glaze" if z < .69 else "gold"
    if abs(y-.16) < .061:
        d = hypot(x+.12, z-1.19)
        if (abs(x+.12) < .055 and .71 < z < 1.07) or .108 < d < .215:
            yield 1, "light" if z > 1.29 or y < .127 else "gold"
        if -.1 < x < .053 and (.773 < z < .84 or .90 < z < .96):
            yield 1, "bronze" if x > .02 else "gold"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2]/"assets/voxygen/voxel/orun/rinse.vox"
    data = encode(48, paint, DYES, 9)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Rebake the rinse bench")
    else:
        path.write_bytes(data)
    print("rinse", len(data), "bytes")
