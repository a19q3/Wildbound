"""083 Tempertoe. A kiln animal with two tuning hammers and a ceramic fan."""
import math
from pathlib import Path
import sys

from figure import encode

DYES = dict(
    soot="19132b", iron="302443", violet="513657", clay="9c3540",
    red="df4932", apricot="ff8141", brass="f2a23e", fire="ffc852",
    lemon="fff294", china="fff2d4", snow="ffffff", blue="144564",
    glaze="038b9b", steam="48e5cb", frost="c9fff0", ruby="ae1c30",
)


def paint(x, y, z):
    a, side = abs(x), int(x > 0)
    # Low belly and overlapping scalloped plates shed falling clinker.
    if (x/.49)**2+((y+.21)/.59)**2+((z-.524)/.472)**2 < 1:
        band = ((y+.16*a-.46*z)+1.6) % .253
        c = "soot" if z < .26 else "iron" if z < .47 else "violet"
        if z > .61-a*.36:
            c = "clay" if band < .10 else "red" if band < .21 else "apricot"
        if .235 < z < .29 and y > -.19:
            c = "brass"
        yield 0, c
    # Short splayed hind feet, with two black tarsal rings.
    if ((a-.366)/.214)**2+((y+.32)/.256)**2+((z-.242)/.245)**2 < 1:
        yield 0, "iron" if z < .126 else "glaze" if z < .18 else "violet"
    if .25 < a < .57 and -.368 < y < -.097 and z < .087:
        yield 0, "brass" if y > -.17 and a % .16 < .114 else "soot"
    # An enamel half-mask around the eyes. A narrow notch runs to the nose.
    if (x/.448)**2+((y-.231)/.39)**2+((z-.746)/.418)**2 < 1:
        c = "china" if z < .698+.24*a else "soot"
        if z > .862+.52*a:
            c = "apricot" if z > 1.075 else "red" if a > .054 else "fire"
        if .627 < z < .693 and a > .26:
            c = "red"
        yield 1, c
    if ((a-.246)/.14)**2+((y-.514)/.117)**2+((z-.824)/.151)**2 < 1:
        yield 1, "soot" if z > .755 else "glaze"
    if ((a-.222)/.06)**2+((y-.61)/.045)**2+((z-.868)/.057)**2 < 1:
        yield 1, "snow"
    if ((a-.311)/.032)**2+((y-.602)/.048)**2+((z-.783)/.037)**2 < 1:
        yield 1, "steam"
    if (x/.225)**2+((y-.563)/.164)**2+((z-.644)/.117)**2 < 1:
        yield 1, "china" if z < .67 else "fire"
    if (x/.121)**2+((y-.701)/.062)**2+((z-.692)/.063)**2 < 1:
        yield 1, "soot"
    # Broad swept ears with cooling channels on their inside faces.
    t = (a-.298)/.425
    if 0 < t < 1:
        h = z-.821-.44*t*t
        w = y-.257+.198*t
        if (h/.213)**2+(w/.138)**2 < 1-t*t:
            yield 1, "soot" if w < 0 else "steam" if abs(h) < .053 else "glaze"
    # Three separate glazed vanes grow out of the shoulder plates.
    for bone, lean, height in [(4, 0., .92), (5+side, .216, .69)]:
        t = (z-.827)/height
        if 0 < t < 1:
            axis = lean*(1+1.02*t)
            width = .081+.054*math.sin(math.pi*t)
            u, v = a-axis, y+.218+.28*t*t
            if (u/width)**2+(v/.194)**2 < 1.-.88*t**5:
                c = "blue" if abs(u) > .07 else "glaze"
                yield bone, "china" if t > .89 else "steam" if t > .70 else c
    # Forearms end in large forged claws. The two flat soles strike the rail.
    t = (y+.1)/.718
    if 0 < t < 1:
        u, v = a-.365-.24*t, z-.514+.321*t
        if (u/.157)**2+(v/.181)**2 < 1:
            yield 2+side, "iron" if t < .49 else "apricot" if t < .64 else "clay"
    r = math.hypot((a-.583)/.282, (y-.583)/.299)
    if r < 1 and .004 < z < .493-.263*r*r:
        c = "soot" if z < .09 else "brass" if z < .241 else "fire"
        if .109 < z < .194:
            c = "red"
        if z > .324 and abs(a-.581) < .062:
            c = "lemon"
        yield 2+side, c
    for j in range(3):
        if abs(a-.437-.144*j) < .06 and .79 < y < .958 and z < .156-(y-.79)*.60:
            yield 2+side, "china" if y > .887 else "lemon"
    # A soft quenching flash travels from the crest to both sole rims.
    if .956 < r < 1.095 and .049 < z < .143:
        yield 7+side, "frost" if z > .1 else "steam"
    if .71 < a < .95 and abs(y-.62) < .035 and abs(z-.38-1.28*(a-.8)) < .051:
        yield 9, "steam"
    if .516 < a < .589 and .891 < y < .958 and .24 < z < .395:
        yield 9, "lemon"
    # A sloped ceramic seal with a brass liner and four indexing notches.
    # Show this layer only while the settlement holds a finished spare.
    h = z-.284
    radius = math.hypot(x,h)
    depth = y-.86+.22*h
    if .125 < radius < .287 and abs(depth) < .078:
        c = "glaze" if depth > 0 else "blue"
        if radius < .165:
            c = "brass"
        elif min(a,abs(h)) < .044 or radius > .25:
            c = "steam" if h < -.03 else "frost"
        yield 10, c


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun/tempertoe.vox"
    data = encode(48, paint, DYES, 11)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Tempertoe needs a fresh bake")
    else:
        path.write_bytes(data)
    print("tempertoe", len(data), "bytes")
