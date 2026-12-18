"""The tidal bell. A basalt shelf folds back to reveal a waking eye."""
import math
import sys
from pathlib import Path
from figure import encode


DYES = dict(abyss="102631", sea="2e7076", foam="acead9", teal="4eb6ae",
            moss="809e65", grass="bad374", soil="365a4b", basalt="344457",
            reef="526678", chalk="b4c8bf", cloud="f6e9ba", gold="ffc653",
            iris="e46c28", pupil="1e2636", bark="734839")


def paint(x, y, z):
    a = abs(y)
    wave = math.sin(29*x - 6*y) + .6*math.cos(36*y + 8*x)
    # A wave-cut basalt shelf. The pale bands trace older waterlines.
    r = math.hypot((x-.37)/.68, y/.69)
    if r < 1 + wave*.035:
        floor = .38 + .16*(1-r) + .02*wave
        if z < floor:
            yield 0, ("moss" if floor-z < .08 else "chalk" if .255 < z < .30
                      else "reef" if .197 < z or wave > .76 else "basalt")
    # Three enormous plates with separate mossy crowns.
    for cx, cy, w, peak in ((.48,-.13,.41,1.08),(.09,.17,.28,.72),(.74,.19,.29,.77)):
        d = math.hypot(x-cx-.11*(z-.4), y-cy)/w
        cap = peak - d**2*(peak-.38) + wave*.026
        if d < 1.1 and .32 < z < cap:
            yield 0, ("grass" if cap-z < .09 and d < .73 else "moss" if cap-z < .13
                      else "soil" if cap-z < .17 else "reef" if wave > -.5 else "basalt")
    # Twin spires and the open arch of a drowned belfry.
    if abs(y+.13) < .058 and abs(x-.55) < .137 and .88 < z < 1.34:
        if abs(x-.55) > .071 or z > 1.21:
            yield 0, "moss" if z > 1.295 else "chalk" if z < 1.21 else "cloud"
        elif abs(x-.55) < .04 and 1.115 < z:
            yield 0, "gold"
    for tx, ty, h in ((.16,.15,.87),(.33,.04,1.12),(.81,.24,.95)):
        d = math.hypot(x-tx,y-ty)
        if d < .029 and h-.28 < z < h:
            yield 0,"bark"
        if d < .12 and abs(z-h+.032) < .073-d*.31:
            yield 0,"soil" if z < h-.023 else "grass"
    # A lower windbreak trails the exposed side of the ridge. Thin
    # transverse courses connect the towers without hiding the saddle.
    if -.04 < x < .84 and abs(y-.37+.25*x) < .034 and .45 < z < .68:
        if z > .62 or math.cos(37*x) > .72:
            yield 0,"chalk" if z < .65 else "soil"
    for tx,ty,h in ((-.03,.38,.78),(.22,.44,.75),(.62,.38,.81),(.90,.19,.70)):
        d = math.hypot(x-tx-.14*(z-h),y-ty)
        if d < .022 and h-.27 < z < h:
            yield 0,"bark"
        if d < .11 and abs(z-h+.04) < .08 - d*.49:
            yield 0,"soil" if z<h-.035 else "moss" if z<h else "grass"
    # The blunt snout and scalloped plates share a pivot under the shelf.
    t = (x+.63)/.37
    jowl = t*t+(a/.39)**2+((z-.36-.042*t)/.252)**2
    if jowl < 1 or ((x+.325)/.424)**2+(a/.324)**2+((z-.32)/.205)**2 < 1:
        lip = .307 + .017*math.sin(x*23)
        yield 1, ("pupil" if abs(z-lip)<.024 and x < -.48 else "chalk" if z < lip
                  else "sea" if z < .48 else "reef" if z < .54 else "moss")
    if -.73 < x < -.31 and a < .31 and .46 < z < .59+.18*(x+.73)+wave*.016:
        yield 1, "grass" if z > .56 else "soil"
    if .14 < a < .23 and .52 < z < .94 and abs((x+.52)-.6*(z-.52)) < (.94-z)*.24:
        yield 1, "cloud" if z>.66 else "chalk"
    if -.91 < x < -.5 and .28 < a < .375 and .225 < z < .32 and jowl<1.38:
        yield 1,"cloud" if z<.264 else "chalk"
    if -.93 < x < -.84 and .1 < a < .205 and .46 < z < .52:
        yield 1,"abyss"
    eye = math.hypot((x+.642)*.875,z-.436)
    if eye < .127 and .335 < a < .426:
        yield 1, "abyss"
    if eye < .114 and .41 < a < .472:
        yield 2, ("cloud" if z > .476 and x < -.64 else "pupil" if abs(x+.66)<.036
                  else "gold" if eye < .083 else "iris")
    if eye < .14 and .47 < a < .516:
        yield 3, "pupil" if abs(z-.43)<.024 else "sea"
    if abs(x-.35) < .048+.03*math.cos(8*z) and .61 < a < .72 and .09 < z < .435:
        yield 4, "foam" if abs(x-.35)<.022 else "teal"
    if 1.015 < r < 1.145 and .1 < z < .141 and wave > -.12:
        yield 5, "foam" if wave > .56 else "teal"

    # Vertical strips under the two lips, in metres from the falling
    # water's centre. The rig sets height from the moving jaw to sea level.
    if .29 < a < .35 and z < 1.:
        for i in range(2):
            band = x + math.sin(11*z+3*i)*.014
            if abs(band) < .07 and (abs(x) < .035 or math.sin(20*z+i) > -.15):
                yield 6+i, "foam" if abs(band) < .03 else "teal"
    if .83 < math.hypot(x, y) < .94 and z < .034 and wave > -.35:
        yield 8, "foam" if wave > .42 else "teal"


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2]/"assets/voxygen/voxel/orun/answer.vox"
    data = encode(64, paint, DYES, 9)
    if "--check" in sys.argv:
        if data != path.read_bytes():
            sys.exit("Rebake the tidal bell")
    else:
        path.write_bytes(data)
