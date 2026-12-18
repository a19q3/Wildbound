"""Caption an actual Voxygen replay with its matching CKB development receipts."""
import json
import subprocess
from itertools import groupby
from pathlib import Path
from uuid import UUID


ROOT = Path(__file__).resolve().parents[2] / "target/orun-evidence/spore"
FPS = 24


def stamp(frame):
    cs = round(100 * frame / FPS)
    return f"0:{cs // 6000:02}:{cs // 100 % 60:02}.{cs % 100:02}"


def captions(data, labels):
    record = data["registry"]
    animal = data["assets"][0]
    ident = UUID(bytes=bytes(animal["birth"]["individual"]))
    if not (ident == UUID((ROOT / "shots/individual.txt").read_text())
            and record["identity"] == animal["identity"] and record["homes"] == 2
            and record["old_assignment"] == "revoked" and record["asleep_at_sale"] == 2
            and record["night_deliveries"] == 1 and record["watered"] == 2):
        raise ValueError("the frames and the transaction evidence must come from the same successful run")
    sale = animal["sale"]
    price, fee = sale["shannons"] // 100_000_000, sale["fee"] / 100_000_000
    mint, _, settle, purchase = record["receipts"]
    if purchase["txid"] != sale["pair"][0]["tx_hash"]:
        raise ValueError("wrong sale")
    chapters = {
        "parents": ("01   /   ALICE      ORUN", "Alice 让两只亲代配对，家园休眠时，蛋仍在孵化。", "90 s"),
        "hatch": ("02   /   DEWGULLET", "幼体破壳了。它天生会在夜间活动。", "RHYTHM   0 / 1"),
        "teach": ("03   /   ALICE      ORUN", "夜间浇灌是 Alice 教会它的。", "SKILL   01"),
        "mint": ("04   /   SPORE V3      RNA", "Alice 召回幼体，用出生证明铸造唯一身份。", mint["txid"][:16]),
        "channel": ("05   /   MORPH", "双方签署爬坡运水训练记录，结算时更新 RNA。", "RNA   03   /   "+settle["txid"][:10]),
        "sale": ("06   /   SALE      CKB DEVNET", f"两个家园都在休眠。Bob 支付 {price:,} 测试 CKB 买下幼体。", f"FEE   {fee:.2f} CKB"),
        "arrival": ("07   /   BOB      ORUN", "Bob 在自己的家园接收了它。恢复旧存档也不能让 Alice 再次召唤它。", purchase["txid"][:16]),
        "trail": ("08   /   BOB      NIGHT SHIFT", "夜班开始，幼体自己沿小路赶往水源。", "4.8x"),
        "spring": ("08   /   BOB      NIGHT SHIFT", "夜班开始，幼体自己沿小路赶往水源。", "4.8x"),
        "haul": ("09   /   BOB      NIGHT SHIFT", "装满两单位水，沿修好的路返回草药田。", "4.8x"),
        "pour": ("09   /   BOB      NIGHT SHIFT", "装满两单位水，沿修好的路返回草药田。", "4.8x"),
        "done": ("10   /   BOB      ORUN", "两排草药都浇好了。出生记录、遗传性状和技能仍属于同一只幼体。", "WATER   2 / 2"),
    }
    lines = ["""[Script Info]
ScriptType: v4.00+
PlayResX: 1440
PlayResY: 900
ScaledBorderAndShadow: yes
[V4+ Styles]
Format: Name,Fontname,Fontsize,PrimaryColour,SecondaryColour,OutlineColour,BackColour,Bold,Italic,Underline,StrikeOut,ScaleX,ScaleY,Spacing,Angle,BorderStyle,Outline,Shadow,Alignment,MarginL,MarginR,MarginV,Encoding
Style: Title,Noto Sans CJK SC,46,&H00F7F8F7,&H0,&H0,&H0,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1
Style: Label,DejaVu Sans Mono,23,&H00C9E78E,&H0,&H0,&H0,-1,0,0,0,100,100,1,0,1,0,0,7,0,0,0,1
Style: Small,Noto Sans CJK SC,31,&H00FCFBF4,&H0,&H500B1716,&H0,-1,0,0,0,100,100,1,0,1,1,0,7,0,0,0,1
[Events]
Format: Layer,Start,End,Style,Name,MarginL,MarginR,MarginV,Effect,Text"""]

    def line(start, end, style, position, text):
        lines.append(f"Dialogue: 0,{stamp(start)},{stamp(end)},{style},,0,0,0,,{{{position}}}{text}")

    line(0, len(labels), "Small", r"\pos(48,32)\fsp4", "WILDBOUND")
    line(0, len(labels), "Small", r"\an9\pos(1392,32)", "开发链自动回放    /    "+str(ident)[:8].upper())
    start = 0
    for name, items in groupby(labels):
        end = start + len(list(items))
        section, caption, detail = chapters[name]
        line(start, end, "Label", r"\pos(48,777)", section)
        line(start, end, "Title", r"\pos(46,812)", caption)
        line(start, end, "Label", r"\an9\pos(1392,777)", detail)
        start = end
    (ROOT / "cuts.ass").write_text("\n".join(lines)+"\n", encoding="utf8")


def main():
    labels = (ROOT / "shots/cuts.txt").read_text().splitlines()
    captions(json.loads((ROOT / "registry.json").read_text()), labels)
    subprocess.run([
        "ffmpeg", "-nostdin", "-v", "error", "-y", "-framerate", str(FPS), "-i", "shots/frame-%04d.png",
        "-frames:v", str(len(labels)), "-vf",
        "crop=1440:750:0:162,eq=gamma=1.23,pad=1440:900:0:0:color=0x102224,"
        "drawbox=x=0:y=749:w=iw:h=2:color=0x8ee7c9:t=fill,ass=cuts.ass",
        "-an", "-c:v", "libx264", "-preset", "fast", "-crf", "17", "-pix_fmt", "yuv420p",
        "-movflags", "+faststart", "night-delivery.tmp.mp4",
    ], check=True, cwd=ROOT)
    (ROOT / "night-delivery.tmp.mp4").replace(ROOT / "night-delivery.mp4")
    print(ROOT / "night-delivery.mp4")


if __name__ == "__main__":
    main()
