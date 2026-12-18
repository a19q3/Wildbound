"""Orun field guide 003. One pleated forewing and one fan per shoulder."""
import math
import sys
from pathlib import Path

from figure import encode

OUTPUT = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun"
COLORS = dict(
    ink="18233f", dark="243454", blue="26506b", cream="ffedc5", white="ffffee",
    reed="146253", jade="23956b", lime="8ccc58", vein="dbef8f", amber="ffb126",
    rust="ab3945", red="e95150", coral="ff8672", moss="588e41", stem="266347",
    gold="ffdb3c", sun="ff8619", sky="49f4ea", sea="109ac1", lilac="eb99ff",
    iris="9755ce", plum="5a3d86", earth="814737",
)
DYES = [("sun", "gold"), ("sea", "sky"), ("iris", "lilac")]


def oval(x, y, z, a, b, c):
    return (x/a)**2 + (y/b)**2 + (z/c)**2 < 1


def pleatwing(u, y, z):
    x, side = abs(u), int(u > 0)
    # A seed hull with a striped abdomen and a pale mantle.
    if oval(x, y+.12, z-.34, .211, .40, .192):
        yield 0, "amber" if y < -.16 and int(18*(y+.23*z)) % 3 == 0 else "blue"
    if oval(x, y-.05, z-.395, .235, .15, .205):
        yield 0, "cream" if y > .01 else "amber"
    for foot in (-.135, .178):
        if oval(x-.108, y-foot, z-.111, .055, .057, .134):
            yield 0, "dark"
        if oval(x-.108, y-foot-.03, z-.041, .068, .088, .051):
            yield 0, "amber"
    # A single dark visor behind the two rice-grain lights.
    if oval(x, y-.265, z-.463, .252, .205, .224):
        yield 1, "jade" if z > .57 or y < .235 else "dark"
    if oval(x-.11, y-.432, z-.457, .078, .046, .096):
        yield 1, "ink"
    if oval(x-.117, y-.47, z-.468, .042, .027, .063):
        yield 1, "white" if z > .47 else "gold"
    if oval(x-.206, y-.37, z-.37, .042, .042, .033):
        yield 1, "coral"
    if oval(x, y-.45, z-.341+.68*(y-.45), .043, .115, .046):
        yield 1, "amber"
    # A pair of tuning forks with curled tips.
    if .57 < z < .862 and math.hypot(x-.078-.67*(z-.56), y-.23-.22*(z-.56)) < .032:
        yield 1, "dark"
    if oval(x-.26, y-.308, z-.863, .06, .06, .073):
        yield 1, "gold" if z > .86 else "red"
    # Two leaf blades. The planes on each side of a crease catch different light.
    t = (x-.136)/.82
    if not 0 < t < 1:
        return
    spine = -.015 + .24*t
    width = .296*math.sin(math.pi*t)**.7
    v = (y-spine)/width
    ridge = .507 + .11*t + .057*abs(v) + .021*math.cos((y-.3*x)*33)
    if abs(v) <= 1 and abs(z-ridge) < .034:
        color = "jade" if v < 0 else "lime"
        if v < -.75 or v > .86:
            color = "reed"
        if abs(v) < .095 or (t > .21 and (t-.15*abs(v)) % .205 < .04):
            color = "vein"
        if .56 < t < .83 and abs(v+.18) < .35:
            color = "cream" if abs(t-.7) < .065 else "coral"
        yield 2+side, color
    # Loose pollen clings to the outside seam. Reveal one pair at a time.
    if .22 < t < .96 and -.015 < y-spine-width < .058 and abs(z-ridge) < .055:
        for index, dye in enumerate(DYES):
            yield 6+2*index+side, dye[int(z > ridge)]
    t = (x-.14)/.59
    if 0 < t < 1:
        v = (y+.141+.415*t)/(.235*math.sin(math.pi*t)**.64)
        if abs(v) < 1 and abs(z-.412-.022*math.cos(v*8)-.045*t) < .036:
            color = "red" if v > 0 else "coral"
            if abs(v) > .75 or t > .89:
                color = "rust"
            if abs(v) < .12 or .6 < t < .686:
                color = "cream"
            yield 4+side, color


def bloom(x, y, z):
    r = math.hypot(x, y)
    a = math.atan2(y, x)
    # A scalloped planting ring protects the stems from the path.
    if r < .61+.025*math.cos(10*a) and z < .041:
        yield 0, "earth" if r < .52 else "moss"
    if .49 < r < .6 and .041 < z < .123 and math.cos(11*a) > .65:
        yield 0, "stem" if math.sin(11*a) > 0 else "jade"
    if r < .058 and z < .603:
        yield 0, "stem"
    for i in range(5):
        b = a - i*math.tau/5
        if oval(r*math.cos(b)-.205, r*math.sin(b), z-.08-.31*r-.026*i, .257, .114, .055):
            yield 0, "lime" if i % 2 else "jade"
    for i, (shade, tip) in enumerate(DYES):
        lobe = .5+.5*math.cos([9, 6, 5][i]*a)
        rim = [.326, .27, .29][i] + [.146, .109, .158][i]*lobe
        height = .52 + [.35, 1.22, .68][i]*r*r + .05*lobe
        if r < rim and abs(z-height) < .058:
            yield 1+i, tip if r > rim*.68 else shade
        if oval(x, y, z-.62, .144, .144, .107):
            yield 1+i, "cream" if z > .64 else "amber"
        # The ring must clear the visitor's feet and the tall bell petals.
        if .275 < r < .40 and .692 < z < .863 and math.cos(9*a) > -.20:
            yield 4+i, tip if z > .779 else shade
    # One nodule for a saved seed, then a pair of shoots for the two picks.
    if oval(x, y+.56, z-.23, .12, .107, .16):
        yield 8, "cream" if z > .29 else "amber"
    for side in range(2):
        dx = x - (-.59 if side == 0 else .59)
        if oval(dx, y+.08, z-.195, .044, .048, .24):
            yield 9+side, "stem"
        if oval(abs(dx)-.123, y+.08, z-.214-.7*abs(dx), .141, .083, .058):
            yield 9+side, "lime"
        if oval(dx, y+.08, z-.44, .108, .10, .141):
            yield 9+side, "vein" if z > .5 else "jade"
    # A wind arrow cut like a leaf at the keeper's waiting place.
    if z < .041 and abs(y) < .35 and abs(x) < .233*(1-(y/.35)**2):
        yield 7, "vein" if abs(x) < .038 or abs(y-.035+abs(x)) < .045 else "jade"


if __name__ == "__main__":
    for name, shape, count in [("pleatwing", pleatwing, 12), ("pleatbloom", bloom, 11)]:
        path = OUTPUT / (name+".vox")
        data = encode(48, shape, COLORS, count)
        if "--check" in sys.argv:
            if path.read_bytes() != data:
                sys.exit(f"{name} needs a fresh bake")
        else:
            path.write_bytes(data)
        print(name, count, "parts,", len(data), "bytes")
