"""A split ceramic vane, a worn copper ring and two slip-glazed footholds."""
from pathlib import Path
import math
import sys
from figure import encode

DYES = dict(
    umber="582e30", red="ab4c28", foil="ef9643", brass="ffd774", sun="fffbca",
    slate="202538", ink="102731", glaze="087779", green="19b7a0", sky="29c7ee",
    ring="8afff0", foam="efffff", cork="a45832", straw="e8b356", leaf="86aa47",
)


def shapes(x, y, z):
    a, b = abs(x), abs(y)
    r = math.hypot(x, y)
    sector = math.atan2(y, x)
    # The central ring has a worn brass edge and two contrasting footprints.
    if z < .05 and .49 < r < .62 and abs(math.sin(sector*6)) > .11:
        yield 0, "brass" if r > .535 else "red"
    if z < .05 and ((x-.071*y)/.28)**2 + ((b-.179)/.097)**2 < 1:
        yield 0, "foil" if x > -.127 else "umber"
    if z < .052 and a < .48 and b < .47 and a+b < .77:
        yield 1, ("ring" if max(a, b) > .39 else "glaze") if abs(a-.13)-y > .04 else "sky"
        if abs(b+.92*a-.279) < .061:
            yield 1, "foam"
    # Wheel turns around its horizontal axle at 0.74 metres.
    if a < .53 and b < .32 and z < .18:
        yield 2, "slate" if z < .08 else "glaze" if a < .43 else "brass"
    if abs(a-.35) < .081 and abs(y-.19) < .07 and z < .88:
        yield 2, "brass" if z > .73 else "umber"
    if a < .433 and abs(y-.19) < .066 and .69 < z < .811:
        yield 2, "foil"
    h = z-.75
    d = math.hypot(x, h)
    th = math.atan2(h, x)
    if b < .112 and .42 < d < .535:
        yield 3, "brass" if d > .48 else "umber"
    if b < .072 and d < .47 and abs(math.sin(th*4))*d < .113:
        yield 3, "cork"
    if b < .158 and .454 < d < .591 and abs(math.sin(4*th)) < .68:
        yield 3, "ring" if d > .537 else "green" if b > .11 else "glaze"
    if d < .169 and b < .186:
        yield 3, "sun" if d < .071 else "brass" if b > .14 else "red"
    # Screen, reverse arrow, short arc, spray and the two reed tufts.
    if a < .08 and b < .397 and .08 < z < .838:
        yield 4, "brass" if b > .34 or z > .75 else "straw" if int(12*z)%2 else "umber"
    if -.651 < x < .664 and z < .064 and (b < .083 or (.045 < x and abs(b-.67*(.622-x)) < .107)):
        yield 5, "sun" if z > .04 else "foil"
    if a < .54 and y*y+(z-.30)**2 < .0047+.0016*math.cos(x*34):
        yield 6, "foam" if z > .325 else "sky" if z < .291 else "ring"
    if (r < .257 and z < .06) or (abs(r-.09-.52*z)<.04 and z < .29+.13*math.cos(7*sector)):
        yield 7, "sky" if z < .14 else "foam"
    if r < .39 and z > .09 and z < .56+.24*math.sin(sector*5) and abs(r-.031-.39*z)<.036:
        if abs(math.sin(5*sector)) < .48:
            yield 8, "leaf" if z > .32 else "glaze"


# Reuse the same geometry for both tiles, both tufts and six stream sections.
BONES = ((0,), (1, 2), (3,), (4,), (6,), (5,), (7, 8, 9, 10, 11, 15), (12,), (13, 14))


def paint(x, y, z):
    for shape, color in shapes(x, y, z):
        for bone in BONES[shape]:
            yield bone, color


def splash_line(x,y,z):
    # Wet pads on both sides of the brass inlay. Three toe marks and a
    # short spray of droplets point the same way as the jet.
    if z>.05:
        return
    for n,(u,v) in enumerate(((-.80,.09),(-.49,-.10),(-.21,.07),(.13,-.09),(.52,.11),(.82,-.06))):
        a,b=(x-u)*1.48,(y-v)*(-1 if n%2 else 1)
        if ((a+.02)/.135)**2+(b/.108)**2<1:
            yield 0,"deep" if b<-.05 else "water" if a<.05 else "teal"
        elif (a-.15)**2+(b-.011)**2<.055**2 or (a-.107)**2+(abs(b)-.097)**2<.043**2:
            yield 0,"teal"
        elif (a+.146)**2+(b-.146)**2<.035**2 or (a+.081)**2+(b-.21)**2<.024**2:
            yield 0,"glint"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2]/"assets/voxygen/voxel/orun/spray.vox"
    data = encode(48, paint, DYES, 16)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Rebake the wet boot assembly")
    else:
        path.write_bytes(data)
    print("spray", len(data), "bytes")
    line=encode(48,splash_line,dict(deep="134355",water="14657d",teal="2698ab",glint="62d0dc"),1)
    path=path.with_name("splash_line.vox")
    if "--check" in sys.argv:
        if line!=path.read_bytes():
            sys.exit("Rebake the splash line")
    else:
        path.write_bytes(line)
