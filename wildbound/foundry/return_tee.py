"""The tee beside the step, ceramic channel covers and a travelling float."""
from math import hypot
from pathlib import Path
import sys

from figure import encode
from wash_bowl import DYES


def paint(x, y, z):
    # Valve body, flanged inlet and vertical bearing.
    u, v, h = x-.43, y-.76, z-.67
    if .13 < x < .43 and hypot(v, h) < .126:
        yield 0, "brass" if .23 < x < .31 else "bronze"
    if z < .76 and hypot(u, v) < .117:
        yield 0, "copper" if u > 0 else "bronze"
    if .16 < z < .243 and hypot(u, v) < .153:
        yield 0, "brass"
    rad = hypot(u, h)
    if .54 < y < .93 and rad < .24:
        if y > .61:
            yield 0, "copper" if h > 0 else "bronze"
        else:
            yield 0, "blue" if rad < .169 else "brass"
    if .42 < y < .54:
        if rad < .076:
            yield 1, "glint"
        if -.338 < h < 0 and abs(u) < .047:
            yield 1, "pewter"
        if hypot(u, h+.304) < .098:
            yield 1, "porcelain" if u < -.03 else "ember"
    # Thin inspection slots are set flush into the clay bedding. Scale
    # the plain stretches along their length, keeping the elbows round.
    if abs(x) < .5 and abs(y) < .138 and z < .07:
        for bone in (2, 3):
            yield bone, "bronze" if abs(y) > .085 else "spring"
    if hypot(x, y) < .181 and z < .095:
        for bone in (4, 5):
            yield bone, "jade" if hypot(x, y) < .11 else "copper"
    if hypot(x, y) < .252 and z < .146:
        r = hypot(x, y)
        yield 6, "brass" if .177 < r < .221 else "jade" if r < .177 else "bronze"
    for i in range(3):
        if hypot(x, y) < .124-.03*i and .051 < z < .21-.05*i:
            yield 7+i, "silver" if i == 0 else "wake"
    # A spindle climbs as the stroke arrives. The exit flag stays up
    # until the next reading, including in the still presentation.
    if .113 < z < .411 and hypot(x, y) < .081:
        yield 10, "glint" if z > .29 else "rim"
    if .11 < z < .194 and abs(x) < .072 and abs(y) < .21:
        yield 11, "ember"
    if z < .073 and abs(x) < .043 and abs(y) < .14:
        for bone in range(12,16):
            yield bone, "brass"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2]/"assets/voxygen/voxel/orun/return_tee.vox"
    data = encode(48, paint, DYES, 16)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Rebake the return tee")
    else:
        path.write_bytes(data)
    print("return_tee", len(data), "bytes")
