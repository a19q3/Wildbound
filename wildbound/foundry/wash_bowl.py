"""The pump stops. The sixth teaspoon keeps time. The east bank faces +X."""
from math import atan2, cos, hypot
from pathlib import Path
import sys

from figure import encode


DYES = dict(
    ink="182a39", pitch="3f2831", cedar="8e4830", wood="b26136", honey="d88342",
    bronze="813719", copper="da6b27", brass="ffaf43", glint="ffdf8a",
    porcelain="cba67a", cream="916748", blue="174059", deep="092a36", jade="126167",
    spring="10455d", rim="208e91", wake="429eac", returnwater="247c74",
    ember="cc3923", silver="a8c8cb", pewter="547481",
)


def paint(x, y, z):
    a, b = abs(x), abs(y)
    # Two feet bridge the copper channel. A woven strap binds each end.
    if a < .93 and b < .48 and z < .105:
        dye = "wood" if z > .05 else "pitch"
        if b > .375 or abs(y) < .07:
            dye = "cedar"
        if .64 < a < .77:
            dye = "copper" if b > .33 else "bronze"
        if a > .795 and .27 < b < .375:
            dye = "brass"
        yield 0, dye
    if -.77 < x < -.54 and b < .73 and .07 < z < 1.32:
        if b > .55 or z > .54:
            dye = "cedar" if b < .66 else "pitch"
            if abs(z-.61) < .05 or abs(z-1.25) < .05:
                dye = "copper"
            yield 0, dye

    # Shallow runners and a landing shelf on the north edge. The
    # carriage moves independently of the housing and valve.
    if -.30 < x < .47 and .44 < y < .988 and .02 < z < .21:
        dye = "cedar" if x < -.21 or x > .38 or z < .12 else "wood"
        yield 0, "bronze" if y > .90 or (.126 < z < .155) else dye
    if .16 < abs(x-.10) < .23 and -.46 < y < .29 and .104 < z < .144:
        yield 0, "bronze"
    # Thick flared porcelain. The inside keeps one turquoise tide line
    # after the bowl empties. The loose ring sits above either water plane.
    r = hypot(x-.10, y)
    if r < .25 and .096 < z < .20:
        yield 11, "bronze" if z < .14 else "brass"
    if .173 < z < .52 and r < .445:
        if z < .22 or r > .35:
            if z > .45:
                dye = "blue" if r < .412 else "bronze"
            elif r < .382 or z < .21:
                dye = "cedar" if z < .21 else "porcelain"
            elif z < .248:
                dye = "brass"
            elif .28 < z < .41:
                dye = "blue" if cos(12*atan2(y, x-.10)) < .4 else "jade"
            else:
                dye = "porcelain"
            yield 11, dye
    # A brass ferry arrow appears under the returned water when drained.
    if .199 < z < .244 and -.189 < y < .18:
        if abs(x+.021) < .024 or (-.189 < y < -.077 and abs(x+.021) < y+.194):
            yield 1, "brass"
    if .304 < r < .35 and .39 < z < .425:
        yield 1, "jade" if x > .08 else "rim"
    if r < .342 and .235 < z < .276:
        yield 2, "spring" if r < .28 else "jade"
        yield 3, "returnwater" if r < .28 else "copper"
        if .236 < r < .291:
            yield 4, "wake"

    # On the left, a rotor of six worn blades and an offset red crank.
    rw = hypot(y+.37, z-.987)
    if -.52 < x < -.36 and rw < .35:
        if rw > .29 or rw < .09 or cos(6*atan2(z-.987, y+.37)) > .44:
            dye = "copper" if rw > .285 else "honey"
            if rw < .09 or rw > .32:
                dye = "brass"
            if x < -.465:
                dye = "bronze"
            yield 5, dye
    if -.365 < x < -.25 and (hypot(y+.37, z-1.21) < .076 or rw < .067):
        yield 5, "ember" if rw > .1 else "glint"

    # Opposite the rotor, a glazed saucer with three stops. Its pointer
    # has an oval spoon bowl and a short copper counterweight.
    ry, rz = y-.37, z-.985
    rd = hypot(ry, rz)
    if -.55 < x < -.424 and rd < .354:
        dye = "deep" if rd < .29 else "brass" if rd > .324 else "copper"
        if x < -.50:
            dye = "bronze"
        yield 0, dye
    if -.428 < x < -.374:
        for i, (u,v) in enumerate([(-.193,.135), (0.,.24), (.193,.135)]):
            if hypot(ry-u, rz-v) < .052:
                yield 0, "cream"
                yield 7+i, "glint" if i == 2 else "rim"
    if -.367 < x < -.29:
        if (abs(ry) < .021 and -.14 < rz < .112) or (ry/.085)**2 + ((rz-.14)/.083)**2 < 1:
            yield 6, "pewter" if hypot(ry, rz-.14) < .042 else "silver"
        if hypot(ry, rz+.134) < .046 or rd < .04:
            yield 6, "brass"
    # A pull on the east lip. Upright while open, folded on its axle at rest.
    if .59 < x < .718 and b < .112 and .102 < z < .214:
        yield 0, "bronze"
    if .62 < x < .68 and b < .046 and .187 < z < .4:
        yield 10, "brass"
    if .59 < x < .713 and b < .178 and .36 < z < .476:
        yield 10, "porcelain" if b > .14 else "ember"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2]/"assets/voxygen/voxel/orun/wash_bowl.vox"
    data = encode(48, paint, DYES, 12)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Rebake the wash bowl")
    else:
        path.write_bytes(data)
    print("wash_bowl", len(data), "bytes")
