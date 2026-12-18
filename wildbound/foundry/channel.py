"""Spring Cut field studies. +Y is forward, Z is up. Coordinates are metres."""
import json
import math
import sys
from pathlib import Path

from figure import encode

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "assets/voxygen/voxel/orun"
COLORS = dict(
    ink="192236", shadow="303253", white="fff5d7", bone="f1c98b",
    teal="11616a", jade="1a9790", mint="6edeb8", foam="b4f9ca",
    bronze="974f29", ochre="d88b36", wheat="ffd260", fire="f46032",
    rust="a73528", plum="703041", lilac="a69aca", blue="54548b",
    moss="60864a", sprout="acc954", mud="805335", silt="bb7851",
)
BONES = ["trunk", "mask", "foot_l", "foot_r", "arm_l", "arm_r", "tool"]


def oval(x,y,z,a,b,c,p=2):
    return abs(x/a)**p + abs(y/b)**p + abs(z/c)**p < 1


def eye(x,y,z):
    if oval(x,y,z,.098,.067,.116,3):
        if y > .016 and -.02 < x < .052 and .015 < z < .082:
            return "white"
        return "ink" if z > -.061 else "wheat"


def spoutail(u,y,z):
    # A round ceramic mouth at the end of a hollow, striped dorsal crook.
    x, side = abs(u), int(u > 0)
    if oval(x,y+.07,z-.41,.32,.49,.34):
        stripe = abs(y+.07+(z-.45)*.48)
        yield 0, "white" if z < .37 else "mint" if .12 < stripe < .21 else "jade"
    if oval(x,y-.34,z-.69,.392,.395,.315,2.6):
        c = "teal" if z>.61 else "foam"
        if z>.86 and abs(x-.55*(y-.22)) < .08: c="mint"
        yield 1,c
    if oval(x,y-.699,z-.606,.197,.121,.094,3):
        yield 1,"wheat" if z>.59 else "bronze"
    if c:=eye(x-.201,y-.683,z-.745):
        yield 1,c
    if oval(x-.379,y-.13,z-.733-(x-.37)*.77,.153,.12,.10):
        yield 1,"fire" if x>.44 else "wheat"
    if oval(x-.186,y+.225,z-.107,.14,.224,.105,3):
        yield 2+side,"teal" if y<-.08 else "mint"
    if oval(x-.30,y-.18,z-.292+.54*(y-.18),.125,.182,.188):
        yield 4+side,"teal" if z>.209 else "jade"
    # Centre line in the YZ plane, flared nozzle pointing forward.
    r = math.hypot(y+.29,z-.911)
    t = math.atan2(z-.911,-(y+.29))
    if y<=-.28 and -.97<t<1.59 and x*x+(r-.424)**2<.164**2:
        yield 6,["teal","jade","mint","jade","teal","bone"][int((t+1)*4)%6]
    if -.30<y<.17:
        opening = math.hypot(x,z-1.335)
        width=.17+.125*max(0,(y+.15)/.32)
        if opening<width and (y<-.055 or opening>width-.091):
            yield 6,"bone" if y>.113 else "ink" if opening<width-.103 else "ochre" if y>0 else "teal"


def rillcomb(u,y,z):
    # A low, plated sand ray with a hinged, graduated comb of long teeth.
    x,side = abs(u),int(u>0)
    if oval(x,y+.18,z-.406,.482,.51,.313):
        yield 0,"bone" if z<.38 else "bronze"
    for i in range(4):
        k = y+.59-.19*i+.35*x
        if oval(x,k,z-.556-i*.022,.39+i*.025,.144,.18):
            yield 0,"wheat" if k<-.058 else "ochre" if x<.32 else "bronze"
    if oval(x,y+.658,z-.338,.19,.299,.125):
        yield 0,"teal" if y<-.83 else "jade"
    if oval(x-.295,y+.223,z-.118,.133,.193,.127,3):
        yield 2+side,"shadow"
    if oval(x-.43,y-.044,z-.223+.32*y,.171,.246,.193):
        yield 4+side,"teal" if z<.218 else "jade"
    if oval(x,y-.30,z-.538,.563,.327,.261,2.5):
        yield 1,"shadow" if z<.59 else "ochre"
    if oval(x-.376,y-.33,z-.748,.145,.159,.157):
        yield 1,"wheat"
    if c:=eye(x-.395,y-.483,z-.759):
        yield 1,c
    if .24<x<.675 and oval(x-.458,y-.125,z-.75-.74*(x-.4),.226,.107,.084):
        yield 1,"jade" if x<.55 else "mint"
    if oval(x,y-.55,z-.447,.57,.182,.103,4):
        yield 6,"wheat" if z>.448 else "bronze"
    tooth=round(u*8)
    if abs(tooth)<=4 and .058+abs(tooth)*.046<z<.456:
        if abs(u-tooth/8)<.046 and abs(y-.65+(.447-z)*-.39)<.064:
            yield 6,"bone" if z>.17+abs(tooth)*.046 else "white"


def claypalm(u,y,z):
    # Pear-shaped marsh dweller. Reed crown and two broad, red paddle hands.
    x,side=abs(u),int(u>0)
    if oval(x,y+.093,z-.524,.356,.333,.478):
        c="shadow" if z<.284 else "blue"
        if y>.038 and x<.243 and z>.38: c="lilac" if abs(z-.604+.47*x)>.06 else "white"
        yield 0,c
    if oval(x-.181,y-.03,z-.143,.143,.209,.159,3):
        yield 2+side,"plum" if y>.139 else "shadow"
    if oval(x,y-.083,z-1.002,.386,.337,.293,2.4):
        yield 1,"blue" if z>1.114 else "bone" if z<.88 else "white"
    if c:=eye(x-.183,y-.385,z-1.005):
        yield 1,c
    if oval(x,y-.413,z-.91,.079,.048,.043):
        yield 1,"plum"
    if oval(x-.31,y+.012,z-1.124-.83*(x-.31),.195,.097,.128):
        yield 1,"lilac" if x>.389 else "blue"
    if oval(x,y-.045,z-1.247,.294,.262,.117):
        yield 1,"moss" if z>1.201 else "sprout"
    if oval(x-.119,y+.092+(z-1.38)*.5,z-1.383,.085,.108,.216):
        yield 1,"sprout" if u>0 else "moss"
    if x<.065 and 1.294<z<1.58 and -.056<y<.045:
        yield 1,"moss"
    if oval(x,y,z-1.596,.11,.123,.126):
        yield 1,"fire" if z>1.581 else "wheat"
    if oval(x-.392,y-.029,z-.703+.407*x,.15,.225,.279):
        yield 4+side,"blue" if z>.543 else "plum"
    if oval(x-.514,y-.277,z-.412,.265,.141,.256,3):
        marked = .072<math.hypot(x-.514,z-.412)<.126
        yield 4+side,"wheat" if marked and y>.35 else "fire" if y>.191 else "rust"
    for i in range(4):
        if oval(x-.318-.135*i,y-.30,z-.647+.035*abs(2-i),.055,.084,.141,3):
            yield 4+side,"rust" if z<.669 else "fire"
    if oval(x,y-.599,z-.146,.29,.16,.144,2.5):
        yield 6,"silt" if z>.148 else "mud"


def main():
    entries=[]
    for number,paint,work,tool in [(5,spoutail,"prime","crook"),(7,rillcomb,"rake","comb"),(8,claypalm,"press","clay")]:
        name=paint.__name__
        model=OUTPUT/(name+".vox")
        data=encode(48,paint,COLORS,len(BONES))
        for locale in ("en","zh-Hans"):
            ft=(ROOT/f"assets/voxygen/i18n/{locale}/hud/orun.ftl").read_text()
            assert "orun-bank-"+work+" =" in ft
        entries.append(dict(id="wildbound:"+name,guide=number,work=work,grid=48,
                            model="voxygen.voxel.orun."+name,bones=BONES[:-1]+[tool]))
        emit(model,data)
    emit(ROOT/"assets/common/orun/channel.json",
         (json.dumps(dict(version=1,habitat="orun.d.gallery.01",species=entries),indent=2)+"\n").encode())


def emit(path,content):
    if "--check" in sys.argv:
        if path.read_bytes()!=content: raise SystemExit("Stale asset "+str(path))
    else:
        path.write_bytes(content)
    print(path.name,len(content))


def board(directory):
    for view in ("blocked", "ridge", "patch", "flow", "wet", "cured", "spoutail", "rillcomb", "claypalm", "smith", "fired"):
        if not (directory / f"bank-{view}.png").is_file():
            raise SystemExit(f"Missing Voxygen view {view}")
    for view in ("tap", "echo", "ore", "groove"):
        if not (directory / f"post-{view}.png").is_file():
            raise SystemExit(f"Missing west post view {view}")

    for view in ("rising", "fled", "roof", "family", "flume", "marks"):
        if not (directory / f"clutch-{view}.png").is_file():
            raise SystemExit(f"Missing wild nursery view {view}")

    for view in ("old", "shored"):
        if not (directory / f"rack-{view}.png").is_file():
            raise SystemExit(f"Missing listening head view {view}")

    def source(name):
        return "Recorded room" if (directory / f"{name}.ron").is_file() else "Pose study"

    template = Path(__file__).with_suffix(".html").read_text()
    page = directory / "channel.html"
    page.write_text(template.replace("__SOURCE__", source("bank"))
                    .replace("__POST_SOURCE__", source("post"))
                    .replace("__RACK_SOURCE__", source("rack"))
                    .replace("__CLUTCH_SOURCE__", source("clutch")))
    print(page)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--board"]:
        board(Path(sys.argv[2]))
    else:
        main()
