"""Spillway bench. Metres from the centre of the work surface, facing east."""
from math import atan2, cos, hypot, pi, sin
from pathlib import Path
import sys

from figure import encode
from wedgeknuckle import LOADS

PALETTE = dict(LOADS, sea="165559", jade="299e91", brass="f8bf52",
               iron="344558", steel="829baa", edgewhite="deece8",
               flow="31bde3", foam="aafffc", pine="a25c32", heart="79462b")


def paint(x, y, z):
    # An oak apron over the block. Diagonal bracing frames a small
    # enamel drop below the paddles. The sides share the same battens.
    wall = max(abs(x), abs(y))
    if .5 < wall < .534 and z < 1.:
        a = x if abs(y) > .5 else y
        stripe = int(8*(a+.5))
        brace = abs(abs(a)*1.24 - (z-.24)) < .05
        if abs(a) > .42 or z < .11 or z > .87:
            yield 6, "grain" if .04 < z < .94 else "oak"
        elif .11 < z < .19 or .78 < z < .87:
            yield 6, "bright" if .30 < abs(a) < .36 else "patina"
        elif abs(a) < .167 and .29 < z < .695:
            drop = hypot(a, z-.45) < .095 or (.45 < z < .62 and abs(a)*1.85 < .62-z)
            yield 6, ("enamel" if a < 0 else "jade") if drop else "sea"
        elif brace:
            yield 6, "flax"
        else:
            yield 6, ("pine", "heart", "bark", "oak")[stripe % 4]

    # A slatted top, through bolts, painted fascia and a return trough.
    if max(abs(x), abs(y)) < .50 and z < .08:
        if abs(x) > .39 and abs(y) > .39:
            yield 0, "bright" if z > .04 else "iron"
        elif y < -.17:
            yield 0, "patina" if abs(x) < .45 and y > -.44 else "copper"
        else:
            yield 0, ("oak", "grain", "end", "grain")[int(8*x) % 4]
    if abs(x) < .5 and -.54 < y < -.50 and z < .095:
        yield 0, "bright" if abs(x) > .38 else "sea"

    # Oak forks hold the iron axle. The brass hub drives the saw on
    # the far side. Leave the foreground clear for the paddle rim.
    u, v = x + .04, z - .4375
    r = hypot(u, v)
    if -.18 < y < -.055 and abs(u) < .18-.22*z and .05 < z < .5:
        yield 0, "iron" if z > .37 else "bark"
    if -.49 < y < .2 and r < .067:
        yield 0, "brass" if y < -.43 else "iron"

    # Two brass hoops, eight spokes and deep green buckets canted into
    # the flow. Only this bone rotates around the horizontal axle.
    if -.446 < y < -.194 and r < .365:
        theta = atan2(v, u)
        ray = theta - round(theta * 4/pi) * pi/4
        if r < .11:
            yield 1, "bright" if y < -.4 else "copper"
        elif .267 < r < .32 and (y < -.38 or y > -.25):
            yield 1, "brass" if r > .30 else "copper"
        elif r > .27 and abs(sin(ray)*r - (r-.32)*.5) < .029:
            yield 1, "enamel" if r > .335 else "jade"
        elif r < .29 and abs(sin(ray)*r) < .023 and abs(y+.32) < .072:
            yield 1, "grain" if cos(4*theta) > 0 else "end"

    # Copper measuring box on the tank side. Water enters at the lip,
    # runs down the buckets, then leaves through the outside trough.
    if -.52 < x < -.225 and -.466 < y < -.17 and .78 < z < .968:
        side = y < -.406 or y > -.224 or x < -.45 or x > -.28
        if side or z < .83:
            yield 0, "bright" if z > .91 else "patina" if x < -.36 else "copper"
        elif z < .94:
            yield 4, "foam" if z > .9 else "flow"
    if -.399 < x < -.275 and -.427 < y < -.23 and .572 < z < .79:
        yield 5, "foam" if z < .64 or -.38 < y < -.35 else "flow"
    if -.41 < x < .05 and -.47 < y < -.25 and .082 < z < .124:
        yield 5, "foam" if x < -.21 else "flow"

    # Twin guide posts flank the feed. An iron blade reciprocates in
    # the guides and cuts into the sapwood of the moving billet.
    if abs(x-.237) < .047 and abs(abs(y-.177)-.225) < .045 and .04 < z < .82:
        yield 0, "brass" if z > .73 or z < .18 else "sea"
    if abs(x-.237) < .055 and -.09 < y < .462 and .76 < z < .82:
        yield 0, "copper" if abs(y-.177) > .18 else "bright"
    if abs(x-.237) < .025 and -.041 < y < .4 and .32 < z < .615:
        if z > .56:
            yield 2, "iron"
        elif z > .39 or int((y+1)*24) % 2 == 0:
            yield 2, "edgewhite" if z < .435 else "steel"
    if -.37 < x < .39:
        ring = hypot(y-.18, z-.265)
        if ring < .16:
            if x > .344 or x < -.31:
                yield 3, ("end", "grain", "flax")[int(20*ring) % 3]
            elif ring > .11:
                yield 3, "bark" if int(19*y+7*z) % 3 else "oak"
            else:
                yield 3, "grain"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun/mill.vox"
    data = encode(96, paint, PALETTE, 7)
    if "--check" in sys.argv:
        if path.read_bytes() != data:
            raise SystemExit(f"Stale model {path}")
    else:
        path.write_bytes(data)
    print(path.name, len(data))
