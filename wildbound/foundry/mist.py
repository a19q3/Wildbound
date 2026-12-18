"""The missing shift. Twin spoor, articulated inspection lantern and fruiting mint."""
import math
import sys
from pathlib import Path

from figure import encode

PAINT = dict(
    iron="27213a", steel="304d5b", pool="156071", jade="208580", moss="4d811f",
    leaf="93c441", mint="65e2b7", sky="bafdf0", milk="fff2bf", amber="ffc435",
    gold="ee9326", copper="b65927", brick="88331f", shell="78486c", red="ec4a53",
    plum="a9366c", plumage="f9938a", pearl="fffbec",
)


def trace(night):
    def paint(x, y, h):
        if h > .082:
            return
        s = abs(x) - .32
        z = y + (.26 if x < 0 else -.26)
        w = .78 if night else 1.
        s /= w
        if (s/.233)**2 + ((z+.093)/.25)**2 < 1:
            if h < .04:
                yield 0, "steel" if night else "brick"
            elif z > -.25 or abs(s) < .143:
                yield 0, "mint" if night else "gold"
        for i in range(-1, 2):
            if ((s-.218*i)/.107)**2 + ((z-.249+.083*abs(i))/(.22 if night else .131))**2 < 1:
                yield 0, "sky" if night else "amber"
        if (s/.065)**2 + ((z+.121)/.063)**2 < 1:
            yield 0, "pearl" if night else "milk"
        if night and (s-.311)**2+(z+.226)**2 < .067**2:
            yield 0, "sky"
    return paint


def lamp(x, y, h):
    r = math.hypot(x, y)
    if -1 < x < .16 and abs(y) < .094 and 1.59 < h < 1.72:
        yield 0, "copper" if h > 1.66 else "iron"
    if r < .076 and 1.17 < h < 1.65:
        yield 0, "iron"
    if r < .41 and .23 < h < 1.18:
        yield 0, "milk" if abs(h-.7) < .28 else "amber"
    if r < .39 + .16*math.sin((h-.985)*8.6) and .983 < h < 1.31:
        yield 0, "copper" if h > 1.13 else "gold"
    if (r < .526 and (.19 < h < .303 or 1.05 < h < 1.15)) or (r < .266 and h < .225):
        yield 0, "iron" if h > .13 else "gold"
    if .46 < r < .509 and .25 < h < 1.1 and abs(math.cos(4*math.atan2(y,x))) > .91:
        yield 0, "brick"
    # The fluted, opaque reed sleeve slides down over the amber lens.
    if .511 < max(abs(x), abs(y)) < .56 and .244 < h < 1.16:
        t = min(abs(x), abs(y))
        yield 1, "mint" if abs(h-.6-.31*t) < .052 else "pool" if int(11*h) % 2 else "jade"


def root(x, y, h):
    r, a = math.hypot(x, y), math.atan2(y, x)
    # Shallow copper trough. Three worn tally cuts below the rolled lip.
    rim = math.hypot(x/.89, y/.66)
    if rim < 1 and h < .28:
        if .81 < rim < .97 and h < .21:
            tally = -.30 < x < .31 and abs((x-.33*h+.15) % .21 - .105) < .028
            yield 0, "milk" if tally and h > .046 else "pool"
        elif h < .073:
            yield 0, "iron"
        elif rim >= .8 and .19 < h < .28:
            yield 0, "gold" if h > .244 else "copper"
        elif rim < .8 and h < .158:
            yield 0, "jade"
    if r < .067 and h < .85:
        yield 0, "moss"
    for i in range(7):
        t = h-.26-.16*(i % 3)
        u, v = r*math.cos(a-i*2.4), r*math.sin(a-i*2.4)
        if 0 < u < .85 and abs(t-.24*math.sin(3.2*u)) < .052 and abs(v) < .213*math.sin(math.pi*u/.85):
            yield 0, "mint" if abs(v) < .035 else "moss" if i%2 else "leaf"
    if (r/(.392+.04*math.sin(7*a)))**2 + ((h-1.04)/.421)**2 < 1:
        c = "red" if h < 1.183 else "gold"
        if h < .92 and math.sin(7*a) < 0:
            c = "plum"
        if abs(h-1.074-.13*math.cos(3*a)) < .045:
            c = "amber"
        yield 1, c
    if 1.39 < h < 1.68 and abs(r - .71*(h-1.39)) < .093 and math.sin(5*a) > 0:
        yield 1, "milk"

    # A string of drops follows the bill. Each is a separate rigid bone.
    if (r/.046)**2 + ((h-.063)/.068)**2 < 1:
        for i in range(2, 7):
            yield i, "sky" if h > .06 else "mint"


def mat(x, y, h):
    # Two cantilevered rails, side lacing and a scalloped, woven end.
    run = abs(x)
    if .75 < run < .86 and h < .167+.18*x*x:
        yield 0, "brick" if h < .041 else "copper" if h < .116 else "iron"
    if run < .938 and abs(h-(.159+.176*x*x)) < .047:
        if y < -.84+.084*math.cos(19*x):
            return
        reed = int(24*(y+1))
        yarn = int(24*(x+1))
        if .69 < run < .774 or abs(y-.717) < .04:
            yield 0, "gold" if (reed+yarn) % 4 else "milk"
        elif abs(y+.64-.10*math.cos(9*x)) < .052:
            yield 0, "mint"
        else:
            yield 0, ("pool", "jade", "pool", "steel")[reed % 4]


if __name__ == "__main__":
    folder = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun"
    for name, painter, count in [("print", trace(False), 1), ("dew", trace(True), 1),
                                 ("lamp", lamp, 2), ("pod", root, 7), ("mat", mat, 1)]:
        data = encode(48, painter, PAINT, count)
        path = folder / f"mist_{name}.vox"
        if "--check" in sys.argv:
            if path.read_bytes() != data:
                sys.exit(f"{name} needs a fresh bake")
        else:
            path.write_bytes(data)
        print(path.name, len(data), "bytes")
