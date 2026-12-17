"""Dewgullet 001. Sections run tail to nose. Dimensions and hinges are in metres.
Each VOX model is a rigid part, ordered as in scene/dewgullet.rs.
"""
from pathlib import Path
from struct import pack
from math import sin, pi
import sys
from arch import chunk

DEST = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/orun"
PAINT = {
    "ink":"182733", "eye":"101621", "white":"fffbe7", "gold":"ffc85c",
    "scale":"214659", "pine":"27696c", "jade":"409489", "mint":"90d6ba",
    "belly":"f2daaa", "cream":"fff0c3", "shadow":"b47649", "clay":"ad4b2e",
    "rust":"d76b36", "fox":"ed9142", "sun":"ffbd58", "lip":"663642",
    "water":"37bdc5", "deep":"147e9b", "foam":"bcfff0", "bowl":"ebbd7e",
}
# longitudinal station, half width, underside, back
BACK = [(-.69,.11,.49,.72),(-.55,.32,.32,.84),(-.32,.38,.29,.89),
        (-.05,.35,.28,.86),(.14,.32,.35,.86),(.33,.28,.47,.94),(.43,.19,.62,.95)]
HEAD = [(.18,.19,.74,1.00),(.32,.37,.71,1.15),(.49,.41,.72,1.18),
        (.64,.35,.74,1.13),(.74,.28,.78,1.02),(.86,.22,.78,.94),(.90,.14,.8,.91)]

def section(stations, x, y, z):
    for (a,w,b,t),(c,u,d,e) in zip(stations,stations[1:]):
        if a <= y <= c:
            f = (y-a)/(c-a)
            w, b, t = w+(u-w)*f, b+(d-b)*f, t+(e-t)*f
            v = 2*(z-b)/(t-b)-1
            if (x/w)**2.7 + abs(v)**2.6 < 1:
                return v
            break
    return None

def paint(x,y,z):
    side = int(x > 0)
    x = abs(x)
    band = section(BACK,x,y,z)
    if band is not None:
        colour = "belly" if band < -.48 else "scale" if band < -.17 else "pine"
        # Three apricot roof plates break into small markings on the flanks.
        scallop = (y+.66-x*.58) % .25
        if band > .10 + .23*(scallop/.25):
            colour = "clay" if scallop < .046 else "sun" if scallop > .21 else "fox"
        if band > .82 and x < .073: colour = "rust"
        if -.16 < band < .06 and scallop < .07: colour = "mint"
        yield 0,colour

    face = section(HEAD,x,y,z)
    if face is not None:
        shade = "cream" if face < -.2 else "pine" if face < .48 else "jade"
        if y > .69 and z < .945: shade = "belly"
        if z > 1.015 + .16*x and x < .09+.14*(y-.4): shade = "sun"
        if x > .16 and y > .48 and .88 < z < 1.08: shade = "ink"
        if x > .31 and .47 < y < .62 and .819 < z < .87: shade = "rust"
        yield 1,shade

    # Glossy eyes sit above the ends of the flattened bill. Lids are a
    # separate layer in the same coordinate frame.
    if ((x-.252)/.099)**2 + ((y-.704)/.096)**2 + ((z-.98)/.108)**2 < 1:
        colour = "eye" if z > .943 else "gold"
        if z > 1.004 and x < .257 and y > .737: colour = "white"
        yield 1,colour
    if .17 < x < .35 and .697 < y < .802 and .87 < z < 1.104:
        yield 13, "ink" if abs(z-.966)<.023 else "pine"
    if .835 < y < .938 and z > .842 and z < .927 and x < .152-.38*(.927-z):
        yield 1,"ink" if not (.05<x<.11 and z>.894 and y>.9) else "scale"
    if .56 < y < .888 and .696 + .19*(y-.56) < z < .809 and x < .257-.24*(y-.56):
        yield 2, "lip" if z>.768 else "cream"

    # Ribbed asymmetrical edges of the folding fan. The hinge is buried
    # behind each cheek, leaving an open notch above the skull.
    a=(x-.268)/.661
    if 0 <= a < 1:
        lower=.907+.288*a*a
        upper=1.052+.37*sin(a*2.36)+.055*sin(a*7*pi)
        plane=.363-.31*a+.18*(z-1.)
        if lower < z < upper and abs(y-plane) < (.084-.052*a):
            vein=(z-.946)/(a+.12)
            colour="rust" if a<.52 else "fox"
            if y < plane-.02: colour="jade"
            if min(z-lower,upper-z)<.051 or a>.915: colour="scale"
            elif min(abs(vein-t) for t in (.32,.55,.84,1.22))<.047: colour="sun"
            elif z>upper-.1: colour="mint"
            yield 3+side,colour

    # Throat folds telescope downwards, with a contrasting meniscus.
    for level,(w,base,depth) in enumerate([(.18,.48,.135),(.238,.335,.203),(.278,.18,.246)]):
        h=(z-base)/(.786-base)
        if 0<h<1 and (x/w)**2+((y-.55-.055*(1-h))/depth)**2+(2*h-1)**2 < 1:
            tone = "cream" if h>.31 else "belly"
            if level and h<.40*level:
                tone="deep" if h < .20 else "water"
                if h>.40*level-.085 or (.085<x<.152 and .38<h<.61 and y>.71): tone="foam"
            if h>.83: tone="shadow"
            yield 5+level,tone

    # A flat three-lobed paddle and four blunt split toes.
    if -.995 < y < -.48:
        t=(-y-.48)/.515
        if x < .094+.128*t+.052*sin(3*pi*t) and abs(z-(.55-.23*t+.13*t*t))<.119-.065*t:
            yield 8,"mint" if t>.79 else "jade" if x>.081 else "pine"
    for i,cy in enumerate((.17,-.41)):
        if z<.51:
            width=.112+.058*(z/.51)
            if abs(x-.258)<width and abs(y-cy)<.106+.044*(z/.51) and z>.06:
                yield 9+side+i*2,"scale" if z<.26 else "pine"
            if abs(x-.258)<.137 and cy-.101<y<cy+.203 and z<.123:
                yield 9+side+i*2,"belly" if y>cy+.138 and int((x-.127)*22)%2==0 else "ink"

    # A small flared salt-glazed bowl hangs by the near lip.
    if .53 < z < .755:
        r=(x*x+(y-.841)**2)**.5
        edge=.101+.43*(z-.53)
        if r<edge and (r>edge-.049 or z<.582):
            yield 14,"pine" if .633<z<.69 else "bowl" if z<.71 else "cream"

def encode(grid):
    paint_ids = {key: i+16 for i,key in enumerate(PAINT)}
    palette = bytearray(1024)
    for key,i in paint_ids.items():
        palette[i*4:i*4+4] = bytes.fromhex(PAINT[key]+"ff")
    parts = [{} for _ in range(15)]
    for x in range(grid):
        for y in range(grid):
            for z in range(grid):
                for bone,c in paint((2*x+1)/grid-1,(2*y+1)/grid-1,(2*z+1)/grid):
                    parts[bone][x,y,z]=paint_ids[c]+1
    data = chunk(b"PACK", pack("<I",len(parts)))
    for part in parts:
        assert part
        cells=b"".join(bytes((*p,c)) for p,c in part.items())
        data+=chunk(b"SIZE",pack("<III",grid,grid,grid))
        data+=chunk(b"XYZI",pack("<I",len(part))+cells)
    data+=chunk(b"RGBA",palette)
    return b"VOX "+pack("<I",150)+chunk(b"MAIN",b"",data)

if __name__ == "__main__":
    DEST.mkdir(exist_ok=True)
    for grid in (32,48):
        path=DEST/f"dewgullet{grid}.vox"
        content=encode(grid)
        if "--check" in sys.argv:
            if content != path.read_bytes(): raise SystemExit(f"Stale model {path}")
        else: path.write_bytes(content)
        print(grid, len(content))
