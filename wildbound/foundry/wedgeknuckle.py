"""Wedgeknuckle. Facing +Y. Stone hands socket into the two shoulder plates.
The signal pennant and two sacks share the rig but stay on the ground until pickup.
"""
from pathlib import Path
import sys
from figure import encode

COLORS = {
    "basalt": "323442", "coal": "1b1c29", "slate": "585464", "ash": "928482",
    "earth": "672c29", "red": "af4023", "clay": "d76629", "amber": "fa9930",
    "cream": "ffe4a1", "glint": "eaffff", "turquoise": "32ecdb",
    "rope": "ffd26c", "cloth": "257979", "rim": "4f3029", "oak": "af6536",
}


def paint(u, y, z):
    side = int(u > 0)
    x = abs(u)
    # Tapered apron, splayed boots, enamel clasp and diagonal shoulder sling.
    if ((z-.54)/.495)**2 + (x/.365)**2 + ((y+.06)/.36)**2 < 1:
        c = "earth" if y < 0 else "red"
        if y > .15 and z > .31:
            c = "amber" if x < .16 else "clay"
        if .35 < z < .42 or abs(z-.62+u*.64) < .061:
            c = "rim" if x > .07 else "cream"
        yield 0, c
    if .08 < z < .40 and ((x-.199)/.155)**2 + ((y+.025)/.171)**2 < 1:
        yield 2+side, "basalt" if z < .25 else "earth"
    if z < .17 and ((x-.193)/.182)**4 + ((y-.038)/.252)**4 < 1:
        yield 2+side, "ash" if y > .191 and x < .30 and int(x*21)%2 else "coal"

    # Broken chevrons in the natural terracotta crest. A narrow recessed mask
    # between flaring cheek pieces, with one luminous seam over each eye.
    if (x/.397)**2.7 + (abs(y-.125)/.388)**2.7 + (abs(z-.903)/.324)**2.7 < 1:
        c = "clay" if z > 1.05 else "red"
        if z > 1.14:
            c = "cream" if .073 < abs(y-.132+x*.9) < .15 else "amber"
        if y > .28 and .759+x*.14 < z < 1.01+x*.31:
            c = "coal"
        if .743 < z < .844 and y > .23 and x > .20:
            c = "cream"
        yield 1, c
    if .423 < y < .54 and .095 < x < .256 and abs(z-.861-.36*x) < .056:
        yield 7, "glint" if x < .145 else "turquoise"
    if y > .445 and y < .623-x*.38 and x < .17 and .731+x*.48 < z < .915-x*.21:
        yield 1, "ash" if z > .86 else "basalt"
    if .91 < z < 1.33 and -.193 < y < .165 and abs(x-.195-.34*(z-.91)) < .102:
        if y < .166-(z-.91)*.68:
            yield 1, "cream" if z > 1.24 else "clay" if y < -.05 else "amber"

    # The left chisel is smaller. The right hammer has a broad split basalt
    # cutting edge and a pale vein that winds around the striking face.
    if ((x-.385)/.21)**2 + (y/.204)**2 + ((z-.671)/.215)**2 < 1:
        yield 4+side, "amber" if z > .775 else "red"
    h = (z-.124) / (1 if side else .73)
    a = abs(x-.537)
    if 0 < h < .66 and a < .192+.072*h:
        if -.025-h*.118 < y < .583-h*.37-a*.47:
            c = "basalt" if y < .21 else "slate"
            if h > .46:
                c = "clay" if h > .53 else "amber"
            elif .17 < h+a*.39-y*.18 < .24:
                c = "cream"
            elif h < .066 or y > .39:
                c = "ash"
            if not (a < .035 and h < .123 and y > .24):
                yield 4+side, c

    # A pair of tied canvas sacks seats in the saddle. The same bone is
    # translated to the foot of the pennant when the order is reserved.
    if ((x-.196)/.18)**4 + ((y+.438)/.204)**4 + ((z-.691)/.256)**4 < 1:
        c = "cloth" if z < .836 else "oak"
        if abs(x-.18) < .041 or .708 < z < .77:
            c = "rope"
        yield 6, c
    if .866 < z < 1.002 and abs(x-.188) < .086 and abs(y+.45) < .07:
        yield 6, "rope" if z > .94 else "rim"

    # Independent world-space survey stake, brass toe and folded pennant.
    if -.59 < u < -.49 and abs(y-.595) < .059 and z < 1.51:
        yield 8, "amber" if z > 1.38 or z < .15 else "rim"
    if .52 < y < .68 and -.69 < u < -.39 and z < .104:
        yield 8, "oak"
    if -.988 < u < -.56 and abs(y-.593+.22*(x-.56)) < .032 and 1.029 < z < 1.385:
        if x < .993-.58*max(0, .14-abs(z-1.194)):
            yield 8, "cream" if abs(z-1.185)+abs(x-.74) < .119 else "cloth"


    # Loose spoil before compaction, displayed below the striking face.
    if max(abs(y), x) < .446 and z < .41 - .27 * (x + abs(y)):
        band = int((u+y)*13 + z*16)
        yield 9, "oak" if band%5 else "ash"


# Cargo has a separate file. The wild, journal and juvenile rigs
# do not load workshop props. All dimensions use the same saddle origin.
LOADS = {
    "bark": "603725", "oak": "ae6632", "grain": "d5964c", "end": "ffcd7e",
    "rope": "f9d584", "twine": "b57a44", "tie": "247c76", "enamel": "8ae7ce",
    "soot": "222130", "ash": "4a4754", "shine": "797780", "basket": "895336",
    "clay": "c35535", "fired": "ec8949", "glaze": "fff0bb",
    "husk": "955431", "flax": "de9f48", "fibre": "ffe5a3",
    "copper": "c15a3a", "edge": "ff9954", "bright": "ffc486", "patina": "2b7268",
}


def coil(x, y, z):
    # Three wraps and a turquoise keeper. The centre stays hollow.
    radius = (x*x + z*z)**.5
    if .102 < radius < .232 and abs(y) < .116:
        if abs(x) < .044:
            return "tie" if z < 0 or abs(y) < .073 else "enamel"
        if radius < .131:
            return "husk"
        return "fibre" if (z*9 + x*4 + y*13) % 1 < .4 else "flax"


def cargo(u, y, z):
    x = abs(u)
    depth = abs(y)
    # Saw marks, exposed end grain and two green lashings on a matched pair.
    for layer in range(2):
        h = z - .12 - layer*.205
        length = .58 - .05*layer
        if abs(h) < .083 and x < length and depth < .146:
            stripe = int((u + .6)*6 + y*13 + 18*h) % 7
            c = "grain" if stripe in (1, 2) else "oak"
            if h > .047 or depth > .102 and h > 0:
                c = "grain"
            if x > length - .044:
                c = "end" if abs(h) < .045 or depth < .083 else "grain"
            yield 0, c
    band = abs(x-.31)
    if band < .055 and depth < .17 and z < .45:
        yield 0, "tie" if band < .03 else "enamel"
    if band < .065 and -.211 < y < -.152 and abs(z-.225) < .055:
        yield 0, "rope"

    # Each bundle has its own saddle and straps. Players can count the
    # exposed ends of the actual payment even when the animal is returning.
    bundles = (
        ((0., .172, 0.),),
        ((0., .172, -.036), (0., .474, .045)),
        ((-.15, .172, -.052), (.15, .172, .028), (0., .434, .063)),
    )
    for model, stack in enumerate(bundles, 5):
        for i, (side, height, shift) in enumerate(stack):
            r = ((y-side)**2 + (z-height)**2)**.5
            along = abs(u-shift)
            if .236 < x < .309 and .145 <= r < .185:
                yield model, "rope" if r > .16 else "twine"
            elif r < .154 and along < .61:
                stripe = (int(22*y - 13*z + 2*u) + 2*i) % 5
                c = "bark" if stripe < 3 else "oak"
                if along > .56 and r < .132:
                    c = "end" if .037 < r < .111 else "grain"
                yield model, c
        if .24 < x < .31 and depth < .18 and .025 < z < .12:
            yield model, "twine"
        buckle = -.30 if model == 7 else -.15
        if -.16 < u < .14 and buckle-.06 < y < buckle and .112 < z < .224:
            yield model, "enamel" if abs(u) < .051 else "tie"

    # Two shallow reed scuttles filled with split charcoal.
    d = abs(x-.22)
    radius = max(d, depth) + .34*min(d, depth)
    if radius < .16 + .19*z and .035 < z < .30:
        yield 1, "rope" if .24 < z < .30 else "twine" if int(z*24 + x*8)%3 else "basket"
    if radius < .195 and .285 < z < .48 - radius*.5:
        fleck = int((u + 1)*16 + z*4) + int((y + 1)*12 - z*9)*3
        yield 1, "shine" if fleck%9 == 1 else "ash" if fleck%4 == 1 else "soot"

    # Two open ceramic bores with cream collars. Keep the end holes clear.
    for height in (.15, .445):
        r2 = y*y + (z-height)**2
        if x < .446 and .072**2 < r2 < (.163 if x > .35 else .139)**2:
            c = "glaze" if x > .396 else "tie" if x > .35 else "fired" if z > height else "clay"
            yield 2, c
    if abs(x-.197) < .036 and depth < .158 and 0 < z < .59:
        yield 2, "rope" if depth > .115 else "twine"

    c = coil(x - .252, y, z - .234)
    if c:
        yield 4, c

    # Cast blanks nest in the sprung saddle. Turquoise seals face aft.
    for height in (.13, .343):
        h = z-height
        if abs(h) < .092 and x < .41 - h*.36 and depth < .167-h*.31:
            c = "bright" if h > .057 else "edge" if x > .325 or h > .012 else "copper"
            if y < -.094 and x + abs(h) < .095:
                c = "patina"
            yield 3, c
    if abs(x-.23) < .046 and depth < .202 and z < .46:
        yield 3, "tie" if z < .416 else "enamel"


if __name__ == "__main__":
    directory = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun"
    for name, body, colors, count in [
        ("wedgeknuckle", paint, COLORS, 10),
        ("wedge_loads", cargo, LOADS, 8),
    ]:
        path = directory / f"{name}.vox"
        content = encode(48, body, colors, count)
        if "--check" in sys.argv:
            if content != path.read_bytes():
                raise SystemExit(f"Stale model {path}")
        else:
            path.write_bytes(content)
        print(path.name, len(content))
