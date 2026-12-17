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
    ("orun", "Orun", "年迈 · 狭长脊柱与破裂甲片"),
    ("iria", "Iria", "新生 · 宽缓软甲与热裂隙"),
    ("juvenile", "假想后代", "继承 Orun 脊柱和 Iria 背甲"),
]
LAYERS = [
    ("flight", "Voxygen 鸟瞰", "同一机位与日照 · 原生远景网格 · 无近景区块和聚落"),
    ("relief", "地形", "海拔共用色标 · 海蓝 / 低地绿 / 85 m 赭黄 / 220 m 雪白"),
    ("water", "水文", "深蓝为海洋 · 青色随汇流量增强 · 亮青为河道 · 湖蓝为湖泊"),
    ("ecology", "生态", "深绿为森林 · 浅绿为草地 · 黄褐为干地 · 灰白为雪地 · 朱红标示地热指数 ≥ 0.6"),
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
               f'<dt>陆地投影</dt><dd>{m["land"] * 0.001024:.2f} km²</dd>'
               f'<dt>峰顶海拔</dt><dd>{m["peak"]:.0f} m</dd>'
               f'<dt>河流 / 湖泊格</dt><dd>{m["river"]:.0f} / {m["lakes"]:.0f}</dd>'
               f'<dt>平均湿度</dt><dd>{m["humidity"]:.3f}</dd>'
               f'<dt>平均树木密度</dt><dd>{m["forest"]:.3f}</dd>'
               f'<dt>高地热格</dt><dd>{m["geothermal"]:.0f}</dd></dl></article>')


page = """<!doctype html><html lang="zh"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Wildbound · 太古种地貌图谱</title>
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
<h1>太古种地貌图谱</h1><nav>"""
for key, label, note in LAYERS:
    page += f'<button data-id="{key}" data-note="{note}" aria-pressed="{str(key == "flight").lower()}">{label}</button>'
page += f'</nav><p id="note">{LAYERS[0][2]}</p><section>' + "".join(figures())
page += """</section><footer>每幅 8.192 × 8.192 km，北朝上。每格 32 m。三组使用相同噪声种子和 15 步侵蚀。
均值仅统计非海洋、非湖泊格。地热指数是模拟输入。点击图像放大。<br>
离线对照样本省略了泵房手工区域。假想后代用于验证参数遗传，尚未接入繁育玩法。</footer></main>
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
