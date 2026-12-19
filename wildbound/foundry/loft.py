"""Oiled reed frame, two hooks, a pennant and rain shutters."""
from pathlib import Path
import sys

from figure import encode
from wedgeknuckle import LOADS, coil

PALETTE = dict(LOADS, reed="697738", tips="eabb57", leaf="9cb749",
               flag="df5232", stripe="fff4ca", iron="284453",
               teal="18726f", jade="42a590", rain="49cbef", glint="ccffff")


def paint(u, y, z):
    x = abs(u)
    # A wicker skirt slips over the solid work block. Narrow laths
    # alternate over the four battens and leave the corners exposed.
    edge = max(x, abs(y))
    along = min(x, abs(y))
    if .50 < edge < .546 and z < 1:
        if z < .095 or z > .91 or along > .44:
            yield 5, "bark" if z < .05 else "oak"
        elif abs(along-.29) < .03:
            yield 5, "grain" if z > .72 else "bark"
        elif .37 < z < .53 and along < .08:
            yield 5, "enamel" if z > .48 else "tie"
        else:
            course = int(z*24)
            yield 5, ("husk", "twine", "flax", "grain")[(course + int(7*along)) % 4]
    # Mortised uprights, feet, a transverse bar and a wrapped brass pivot.
    if abs(x - .4) < .047 and abs(y) < .18 and z < .096:
        yield 0, "iron" if abs(y) > .11 else "bark"
    if abs(x - .4) < .045 and abs(y - .04) < .06 and z < .82:
        yield 0, "edge" if .58 < z < .71 else "grain" if u > .4 else "oak"
    if x < .48 and abs(y - .04) < .053 and abs(z - .756) < .046:
        yield 0, "rope" if x > .36 else "end" if z > .75 else "oak"
    if x < .42 and abs(y - .04) < .03 and .17 < z < .22:
        yield 0, "bark"
    if x < .064 and abs(y - .04) < .068 and .78 < z < .935:
        yield 0, "bright" if z > .89 else "patina"
    if -.02 < u < .39 - .085*(abs(z-.87) < .036) and abs(y - .04) < .025 and .81 < z < .94:
        yield 1, "stripe" if .13 < u < .206 else "flag"

    # Hang each damp pair on the bar. Leave gaps between the fibres.
    k = int(24*u)
    if x < .34 and k % 4 != 0 and .22 + .029*(k % 5) < z < .751:
        if abs(y - .04 + .034*(k % 2)) < .031:
            yield 2, "tips" if z < .395 else "leaf" if k % 3 else "reed"
    if x < .34 and abs(y) < .061 and .59 < z < .64:
        yield 2, "twine"

    # Paired louvres slide behind the coil hooks. The two copper runners
    # and a rolled header stay visible with the shutters raised.
    side = abs(y)
    if .13 < side < .18 and .18 < z < .82:
        if .35 < x < .43:
            yield 0, "copper" if .24 < z < .74 else "bright"
        elif x < .35 and z > .70:
            yield 0, "teal" if z < .76 else "enamel"
        elif x < .35:
            row = int(z*24)
            if row in (4, 5):
                yield 6, "edge" if x < .12 else "copper"
            elif row % 3 != 0:
                yield 6, "jade" if row % 3 == 1 else "teal"
    # Short streaks fall just outside each face. Two staggered groups
    # keep droplets inside the same metre of headroom.
    if .18 < side < .23:
        for i, centre in enumerate([-.42, -.29, -.08, .04, .22, .38]):
            if abs(u-centre) < .021:
                height = (.51, .78, .58, .88, .68, .82)[i]
                if height-.12 < z < height:
                    yield 7 + i % 2, "rain" if z > height-.08 else "glint"

    # A pair on each hook. Keep each coil clear of the ground.
    for i in range(2):
        shade = coil((x - .216)*1.18, (y-.26)*1.16, (z - .225 - .39*i)*1.18)
        if shade:
            yield 3 + i, shade
        if abs(x-.216) < .03 and .03 < y < .26 and abs(z - .34 - .39*i) < .021:
            yield 0, "iron"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun/loft.vox"
    data = encode(48, paint, PALETTE, 9)
    if "--check" in sys.argv:
        if path.read_bytes() != data:
            raise SystemExit(f"Stale model {path}")
    else:
        path.write_bytes(data)
    print(path.name, len(data))
