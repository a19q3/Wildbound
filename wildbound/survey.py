"""Bind the three native survey exports into a portable comparison sheet."""
from base64 import b64encode
from csv import DictReader, reader
from hashlib import sha256
from math import isfinite
from pathlib import Path
from struct import unpack
import sys

ROOT = Path(sys.argv[1])
PROFILES = [
    ("orun", "Orun", "Elder · Long spine and cracked plates"),
    ("iria", "Iria", "Young · Soft shell and thermal vents"),
    ("juvenile", "Possible offspring", "Orun spine and Iria shell"),
]
LAYERS = [
    ("flight", "Voxygen aerial view", "Fixed light and camera · Native distant mesh without local chunks or settlements"),
    ("relief", "Relief", "Shared scale · Blue sea / green lowlands / ochre at 85 m / snow at 220 m"),
    ("water", "Water", "Deep blue sea · Cyan brightens with runoff · Bright cyan rivers · Blue lakes"),
    ("ecology", "Ecology", "Dark green forest · Light green grass · Ochre drylands · Grey snow · Red heat index ≥ 0.6"),
]


def check_grid(path):
    fields = ("x y elevation_m water_m downhill_x downhill_y flux humidity "
              "temperature trees biome heat").split()
    with path.open(newline="") as f:
        rows = reader(f)
        if next(rows, None) != fields:
            raise ValueError(f"Invalid survey header in {path}")
        for i in range(256 * 256):
            row = next(rows, [])
            if (len(row) != len(fields) or (int(row[0]), int(row[1])) != (i % 256, i // 256)
                    or not row[10] or not all(isfinite(float(v)) for v in row[2:10] + row[11:])):
                raise ValueError(f"Invalid survey cell {i} in {path}")
        if next(rows, None) is not None:
            raise ValueError(f"Unexpected trailing cells in {path}")


def metrics(key):
    check_grid(ROOT / f"{key}-cells.csv")
    with (ROOT / f"{key}-metrics.csv").open() as f:
        row, = DictReader(f)
    if len(bytes.fromhex(row.pop("sha256"))) != 32:
        raise ValueError("Missing native relief checksum")
    return {k: float(v) for k, v in row.items()}


def figures():
    seen = set()
    for key, name, traits in PROFILES:
        yield f'<article><h2>{name}</h2><p>{traits}</p>'
        for layer, label, _ in LAYERS:
            data = (ROOT / f"{key}-{layer}.png").read_bytes()
            size = unpack(">II", data[16:24])
            expected = (1440, 1080) if layer == "flight" else (256, 256)
            fingerprint = sha256(data).digest()
            if size != expected or fingerprint in seen:
                raise ValueError(f"Unexpected or duplicated {key} {layer} image")
            seen.add(fingerprint)
            uri = b64encode(data).decode()
            hidden = "" if layer == "flight" else "hidden"
            yield (f'<button class="photo" data-layer="{layer}" {hidden}>'
                   f'<img alt="{name} · {label}" src="data:image/png;base64,{uri}"></button>')
        m = metrics(key)
        yield ('<dl>'
               f'<dt>Land area</dt><dd>{m["land"] * 0.001024:.2f} km²</dd>'
               f'<dt>Peak elevation</dt><dd>{m["peak"]:.0f} m</dd>'
               f'<dt>River / lake cells</dt><dd>{m["river"]:.0f} / {m["lakes"]:.0f}</dd>'
               f'<dt>Mean humidity</dt><dd>{m["humidity"]:.3f}</dd>'
               f'<dt>Mean tree density</dt><dd>{m["forest"]:.3f}</dd>'
               f'<dt>Hot cells</dt><dd>{m["geothermal"]:.0f}</dd></dl></article>')


page = """<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Wildbound · Atlas of the Ancients</title>
<style>
body{margin:0;background:#111f29;color:#f3eedc;font:15px/1.6 system-ui,sans-serif}
main{max-width:1560px;margin:auto;padding:3vw 4vw}h1,h2{font-family:Georgia,serif;font-weight:500;line-height:1.15}
h1{font-size:clamp(32px,4vw,62px);margin:14px 0 20px}h2{font-size:29px;margin:16px 0 0}
small{letter-spacing:.19em;color:#edba71}p,footer,dt{color:#abc2c7}p{margin:6px 0 15px}
section{display:grid;grid-template-columns:repeat(3,1fr);gap:2.2vw}article{border-top:1px solid #49606b}
nav{display:flex;gap:10px;flex-wrap:wrap}button{font:inherit;cursor:pointer;color:inherit;background:none;border:none;padding:0}
nav button{padding:6px 14px;border:1px solid #526672}button[aria-pressed=true]{background:#edba71;border-color:#edba71;color:#111f29}
.photo{width:100%;cursor:zoom-in}img{width:100%;display:block}dl{display:grid;grid-template-columns:1fr auto;line-height:2;font-variant-numeric:tabular-nums}
dd{text-align:right;margin:0}dialog{border:0;background:#111f29;padding:0;cursor:zoom-out}dialog img{max-height:90vh;max-width:94vw;object-fit:contain}
dialog::backdrop{background:#050e17ed}footer{border-top:1px solid #49606b;padding-top:16px}
@media(max-width:760px){section{grid-template-columns:1fr}main{padding:24px}}
</style><main><small>WILDBOUND &nbsp; / &nbsp; WORLD SIM &nbsp; 01</small>
<h1>Atlas of the Ancients</h1><nav>"""
for key, label, note in LAYERS:
    page += f'<button data-id="{key}" data-note="{note}" aria-pressed="{str(key == "flight").lower()}">{label}</button>'
page += f'</nav><p id="note">{LAYERS[0][2]}</p><section>' + "".join(figures())
page += """</section><footer>Each map spans 8.192 × 8.192 km with north up and 32 m cells. All three share a noise seed and 15 erosion steps.
Averages exclude ocean and lakes. Heat is an input. Click a map to enlarge.<br>
The offline study excludes the handmade pump district. The offspring tests inheritance outside the playable nursery.</footer></main>
<dialog><img alt=""></dialog><script>
const dialog=document.querySelector('dialog');
for (const tab of document.querySelectorAll('nav button')) tab.onclick=()=>{
 for(const b of document.querySelectorAll('nav button')) b.setAttribute('aria-pressed',String(b===tab));
 document.querySelector('#note').textContent=tab.dataset.note;
 for(const img of document.querySelectorAll('.photo')) img.hidden=img.dataset.layer!==tab.dataset.id;
};
for(const img of document.querySelectorAll('.photo')) img.onclick=()=>{
 dialog.firstElementChild.src=img.firstElementChild.src;
 dialog.firstElementChild.alt=img.firstElementChild.alt;
 dialog.showModal();
};
dialog.onclick=()=>dialog.close();
</script></html>"""
out = ROOT / "index.html"
out.write_text(page)
print(out)
