"""061 Saltspoon. A tide skimmer with a folding sieve and two swept crests."""
import math
from pathlib import Path
import sys

from figure import encode


DYES = dict(
    ink="171631", slate="273060", plum="522662", wine="992956",
    coral="e64a49", peach="ff9360", honey="ffc254", yolk="ffe78b",
    jade="087475", deep="0a4258", teal="0fb9a6", surf="68f2ca",
    shell="fff2c8", salt="fafbff", ice="aeedff", blue="4692d5",
    patina="12676b", copper="c96635", edge="743229", bronze="f39850",
    cane="dba344", stem="69992c", fresh="abdb54", shade="2f642f",
)


def crystals(x, y, z):
    # Interlocking cubic halite forms, high enough to read from the deck.
    for cx, cy, base, radius in [
        (-.48, .66, .31, .129), (-.31, .74, .31, .186), (-.085, .69, .31, .11),
        (.13, .75, .31, .157), (.33, .61, .30, .12), (.47, .76, .34, .094),
    ]:
        u, v, t = x-cx, y-cy, z-base
        if 0 < t < 1.57*radius and max(abs(u+.24*v), abs(v-.24*u)) < radius:
            return "salt" if t > radius else "ice" if t > .05 else "blue"


def inlet(x, y, z):
    # A screen lashed to a copper elbow on the north rim. The cutting has
    # taken root on either side of the sieve, above the old planting bay.
    a = abs(x)
    if z < .11 and a < .571 and -.65 < y < .43:
        yield 0, "edge" if z < .04 else "patina"
    if a < .595 and -.675 < y < .098:
        rim = a > .517 or y < -.584 or y > .01
        if rim and .087 < z < .257:
            yield 0, "bronze" if z > .21 else "copper"
        elif not rim and abs(z-.157-.032*math.sin(24*x)*math.sin(20*y)) < .043:
            yield 0, "cane" if math.sin(24*x)*math.sin(20*y) > 0 else "stem"
        if rim and a > .53 and z < .32 and (y+.03) % .266 < .054:
            yield 0, "yolk"
    # A half-torus with an open, overhanging mouth and a riveted flange.
    tube = math.hypot(x, y-.281)
    if z < .527 and tube < (.209 if z < .18 or .41 < z < .49 else .141):
        yield 0, "patina" if z < .133 or .41 < z < .48 else "copper" if x < .04 else "bronze"
    curve = math.hypot(y+.044, z-.51)
    if z >= .51 and math.hypot(x, curve-.325) < .14:
        yield 0, "bronze" if curve > .37 else "copper" if curve > .23 else "edge"
    mouth = math.hypot(x, y+.37)
    if .45 < z < .55 and .079 < mouth < .19:
        yield 0, "patina" if z > .49 else "honey"
    for i, (lean, height) in enumerate([(.28, .69), (-.14, .85), (.04, .48)]):
        t = (z-.107)/height
        if 0 < t < 1 and abs(a-.408-lean*t*t) < .032+.043*math.sin(math.pi*t):
            if abs(y-.242-.095*(i-1)-.114*t*t) < .056:
                yield 0, "fresh" if t > .67 else "stem" if t > .21 else "shade"
        if i == 1 and .74 < t < 1.12 and abs(a-.408-lean*t*t) < .065 and abs(y-.242-.114*t*t) < .065:
            yield 0, "honey" if t > .99 else "cane"
    c = crystals(x*1.12, y+.973, (z-.2)*1.16+.31)
    if c:
        yield 1, c


def paint(x, y, z):
    a, side = abs(x), int(x > 0)
    # Compact, countershaded hull. Pale broken bars continue onto the tail.
    if (x/.438)**2+((y+.21)/.64)**2+((z-.422)/.38)**2 < 1:
        edge = z+.11*math.cos(7*y)
        band = (y+.68+.38*abs(z-.46)) % .29
        c = "shell" if z < .31 else "deep" if edge < .44 else "jade" if z < .6 else "teal"
        if z > .41 and y < -.15 and band < .069:
            c = "surf" if band < .048 else "deep"
        yield 0, c
    # Heart-shaped hood, pale cheek crescents and a charcoal eye mask.
    if (x/.476)**2+((y-.182)/.421)**2+((z-.665)/.412)**2 < 1:
        c = "plum" if z > .56 else "shell"
        if z > .81 + .18*a or a < .09+.36*(z-.82):
            c = "coral" if z < .976 else "peach"
        if z < .66-.27*a:
            c = "wine"
        if a > .31 and .54 < z < .66 and y > .25:
            c = "honey"
        yield 0, c
    if ((a-.277)/.155)**2+((y-.502)/.126)**2+((z-.769)/.172)**2 < 1:
        yield 0, "shell" if z < .655 else "ink" if z > .734 else "jade"
    if ((a-.246)/.061)**2+((y-.607)/.044)**2+((z-.83)/.065)**2 < 1:
        yield 0, "salt"
    if ((a-.358)/.04)**2+((y-.594)/.044)**2+((z-.713)/.039)**2 < 1:
        yield 0, "ice"
    # The scoop is a wide, shallow concave basket with a serrated brass lip.
    r = math.hypot(x/.777, (y-.642)/.35)
    if r < 1 and .209+.105*r*r < z < .331+.108*r**3:
        tine = (a+.014) % .124
        c = "wine" if z < .259+.102*r*r else "coral" if r < .89 else "peach"
        if z > .277+.091*r*r:
            c = "honey" if tine < .063 else "wine"
        if r > .91:
            c = "yolk" if z > .39 else "coral"
        yield 1, c
    if (x/.263)**2+((y-.50)/.216)**2+((z-.56)/.098)**2 < 1:
        yield 0, "ink" if .10 < a < .15 and z > .606 else "honey" if z > .52 else "coral"
    c = crystals(x, y, z)
    if c:
        yield 2, c
    # Swept quill tips split in two directions like a fountain.
    t = (z-.89)/.58
    if 0 < t < 1:
        flare = .165+.30*t*t
        u, v = a-flare, y-.163+.392*t
        if (u/.118)**2+(v/.188)**2 < .48+.5*math.sin(math.pi*t)-.46*t:
            yield 3+side, "yolk" if t > .78 else "peach" if t > .62 else "coral" if u > -.074 else "wine"
    # Fold the paddles independently around the shoulders.
    t = (a-.315)/.597
    if 0 < t < 1 and abs(z-.405+.133*math.sin(math.pi*t)) < .078 and abs(y+.07+.39*t) < .325*(1-t*t):
        yield 5+side, "surf" if t > .83 else "teal" if t > .45 else "deep"
    if -.99 < y < -.645 and abs(z-.32+.66*(y+.65)) < .095 and a < .19-.68*(y+.645):
        yield 7, "coral" if y < -.91 else "deep"


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun"
    for name, painter, parts in [("saltspoon", paint, 8), ("reed_inlet", inlet, 2)]:
        data = encode(48, painter, DYES, parts)
        path = root / f"{name}.vox"
        if "--check" in sys.argv:
            if path.read_bytes() != data:
                sys.exit(f"{name} needs a fresh bake")
        else:
            path.write_bytes(data)
        print(name, len(data), "bytes")
