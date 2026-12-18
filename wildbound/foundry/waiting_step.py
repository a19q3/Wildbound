"""Copper riser, wet crescent, peep holes and a bead at the end of the lip."""
from math import hypot, sin
from pathlib import Path
import sys

from figure import encode
from wash_bowl import DYES


def paint(x, y, z):
    # Leave the central block level. The brass inlay wraps the wet block.
    if .51 < max(abs(x), abs(y)) < .64 and z < .06:
        dye = "cedar" if abs(y) > .58 else "bronze"
        if abs(x) < .04 or abs(x) > .505:
            dye = "brass"
        yield 0, dye
        if z < .032 and abs(x) < .44:
            yield 1, "wake"
    if z < .032 and hypot(x, y) < .44 and hypot(x, y-.18) > .395:
        yield 0, "porcelain"
    # North riser with three levels and a bent, flared copper pipe.
    if abs(x) < .196 and .68 < y < .91 and z < 1.49:
        dye = "pitch" if abs(x) > .13 else "blue"
        if z < .16 or 1.38 < z or abs(z-.94) < .05:
            dye = "copper" if abs(x) > .13 else "bronze"
        yield 0, dye
    if .59 < y < .685 and abs(x) < .135 and .145 < z < .88:
        yield 0, "jade" if abs(x) < .096 else "brass"
        for i in range(3):
            if hypot(x, z-(.27+.22*i)) < .07:
                yield 2+i, "glint" if i == 2 else "wake"
    if .23 < y < .85:
        r = hypot(x, z-1.285)
        if r < .115:
            yield 0, "copper" if z > 1.28 else "bronze"
        if r < .161 and (.31 < y < .39 or .55 < y < .63):
            yield 0, "brass"
    r = hypot(x, y-.27)
    if 1.09 < z < 1.285 and r < .12:
        yield 0, "bronze" if z < 1.18 else "copper"
    if 1.06 < z < 1.15 and .068 < r < .17:
        yield 0, "glint" if z > 1.1 else "brass"
    if ((z-1.)/.112)**2 + (r/.087)**2 < 1:
        yield 5, "silver" if y < .238 else "rim"
    if .06 < z < 1.1 and r < .079:
        yield 6, "wake" if x > 0 else "returnwater"
    # Four small beads scatter from the point of impact.
    for i, (u,v) in enumerate([(.08,.16),(-.08,.13),(.15,.26),(-.14,.28)]):
        if hypot(x-u, y-v) < .034 and abs(z-.12) < .039:
            yield 7+i, "wake" if i%2 else "silver"
    # A low fan spreads off the end of the pipe. The streaks move
    # separately, leaving the two edges and the inlay legible.
    if -.54 < y < .47 and z < .085:
        edge = .405 - .145*y + .024*sin(y*25)
        if abs(x) < edge and (y < .23 or r < .35):
            vein = abs(x + .033*sin(17*y) + .08*y)
            dye = "rim" if vein < .30 else "returnwater"
            if vein < .094 or .182 < vein < .23 or r < .14:
                dye = "wake"
            if abs(x) > edge-.04 or r < .087:
                dye = "silver"
            yield 11, dye
    if .09 < z < .12 and abs(y-(.19+.88*x*x)) < .024:
        if -.284 < x < .10:
            yield 12, "silver" if x > -.16 else "wake"
        if -.055 < x < .276:
            yield 13, "silver" if x < .20 else "wake"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2]/"assets/voxygen/voxel/orun/waiting_step.vox"
    data = encode(48, paint, DYES, 14)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Rebake the waiting step")
    else:
        path.write_bytes(data)
    print("waiting_step", len(data), "bytes")
