"""066 Shellscript. A salt-glazed spiral, dipped mantle and two brush feet."""
import math
from pathlib import Path
import sys
from figure import encode

COLORS = dict(
    ink="231937", grape="492265", iris="8045ae", lilac="ca9af5",
    pool="114660", teal="087b87", surf="46d6bb", mist="aefff1",
    blush="ff8077", rust="b44138", amber="ff9834", sun="ffce51",
    cream="fff1c9", white="ffffff",
)


def paint(x, y, h):
    u, side = abs(x), int(x > 0)
    # The scalloped skirt carries a dark fringe, the source of the trail.
    if (x/.43)**2 + (y/.89)**2 + ((h-.15)/.15)**2 < 1 + .074*math.sin(27*y):
        yield 0, "grape" if h < .09 else "iris" if h < .16 else "blush"
    if (x/.38)**2 + ((y-.24)/.64)**2 + ((h-.31)/.23)**2 < 1:
        yield 0, "amber"
    if (x/.394)**2 + ((y-.571)/.375)**2 + ((h-.435)/.321)**2 < 1:
        c = "sun" if h > .42 else "cream"
        if h > .59 and u < .085 + (h-.59)*.7:
            c = "amber"
        if y > .84 and abs(h-.358-u*.32) < .021 and u < .099:
            c = "rust"
        if y > .742 and ((u-.27)/.083)**2 + ((h-.39)/.048)**2 < 1:
            c = "blush"
        yield 0, c
    if ((u-.207)/.10)**2 + ((y-.836)/.078)**2 + ((h-.516)/.126)**2 < 1:
        yield 0, "pool" if h < .469 else "ink"
    if ((u-.181)/.047)**2 + ((y-.902)/.032)**2 + ((h-.564)/.044)**2 < 1:
        yield 0, "white"
    # A clock of light ribs leads into a dark ink well on either flank.
    a, b = (y+.202)/.627, (h-.79)/.608
    r, theta = math.hypot(a, b), math.atan2(b, a)
    spin = (theta+12*r) % math.tau
    rim = .038*math.cos(theta*19)*r**3
    if r < 1.05 and r*r + (x/.457)**2 < 1+rim+.056*math.sin(spin):
        c = "pool" if spin < 1.4 else "teal" if spin < 4.6 else "surf"
        if spin < .69:
            c = "cream" if r < .77 else "sun"
        if r > .87 and math.cos(theta*19) > .53:
            c = "mist" if b > 0 else "teal"
        if b < -.23 + .13*math.cos(19*y):
            c = "iris" if b > -.58 else "grape"
        if r < .25:
            c = "ink" if r > .157 else "amber"
        yield 1, c
    if ((u-.454)/.061)**2 + (a/.139)**2 + (b/.136)**2 < 1:
        yield 1, "cream" if b > .039 else "sun"
    if .08 < y < .34 and abs(h-.835+1.64*(y-.34)) < .064 and u < .138:
        yield 1, "blush" if h > 1.09 else "rust"
    # Tapered, independently searching feelers with luminous nibs.
    t = (h-.57)/.524
    if 0 < t < 1 and (u-.225-.212*t)**2+(y-.534-.136*t*t)**2 < (.073-.027*t)**2:
        yield 2+side, "grape" if t < .69 else "blush"
    if ((u-.427)/.107)**2+((y-.668)/.1)**2+((h-1.091)/.146)**2 < 1:
        yield 2+side, "cream" if h > 1.158 else "sun" if h > 1.04 else "amber"
    t = (u-.27)/.385
    if 0 < t < 1 and abs(h-.232-.096*t*t) < .068 and abs(y+.33*t-.154) < .293*(1-t*t):
        yield 4+side, "mist" if t > .82 else "iris" if t > .46 else "grape"


def print_mark(x, y, h):
    # Dipped brush with a leading curl and three separated beads.
    if h > .048:
        return
    line = y - .146*math.sin(4*x)
    r = math.hypot((x-.31)/.49, (y-.04)/.51)
    nib = -1 < x < .38 and abs(line) < .18+.14*x+.028*math.sin(x*14)
    if nib or r < 1 and (y > .09 or x > .25 or r > .74):
        c = "mist" if .72 < r < .89 and x > .42 else "iris" if line > .046 else "grape"
        yield 0, c
    for a, b, size in [(-.46, .32, .14), (-.25, .61, .08), (-.58, -.55, .085)]:
        if math.hypot(x-a, y-b) < size:
            yield 0, "iris" if y < b else "lilac"


def staff(x, y, h):
    # Paint the bank between the waterline and the lip in quarter metres.
    if abs(x) > .044:
        return
    tick = h % .5 < .083
    if abs(y) < .149 or tick and -.42 < y < .42 or h < .176 and abs(y) < .84:
        yield 0, "mist" if tick else "grape" if h > .19 else "iris"


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun"
    for name, painter, count in [("shellscript", paint, 6), ("shellscript_ink", print_mark, 1),
                                 ("shellscript_staff", staff, 1)]:
        data = encode(48, painter, COLORS, count)
        target = root / f"{name}.vox"
        if "--check" in sys.argv:
            if target.read_bytes() != data:
                sys.exit(f"{name} needs a fresh bake")
        else:
            target.write_bytes(data)
        print(name, len(data), "bytes")
