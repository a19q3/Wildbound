"""Caption an actual Voxygen replay with its matching CKB development receipts."""
import json
import os
import subprocess
from itertools import groupby
from pathlib import Path
from uuid import UUID


ROOT = Path(os.environ.get("ORUN_PAIR_FILM", Path(__file__).resolve().parents[2] / "target/orun-evidence/spore"))
GROWTH = os.environ.get("ORUN_GROWTH_REPORT")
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
            and record["night_deliveries"] == (2 if GROWTH else 1) and record["watered"] == 2):
        raise ValueError("the frames and the transaction evidence must come from the same successful run")
    if GROWTH:
        chapters = growth_chapters(data)
    else:
        chapters = wallet_chapters(record, animal)
    render(labels, chapters, ident, data)


def wallet_chapters(record, animal):
    sale = animal["sale"]
    price, fee = sale["shannons"] // 100_000_000, sale["fee"] / 100_000_000
    mint, _, settle, purchase = record["receipts"]
    if purchase["txid"] != sale["pair"][0]["tx_hash"]:
        raise ValueError("wrong sale")
    return {
        "parents": ("01   /   ALICE      ORUN", "Alice pairs two Dewgullets. The egg grows while her home sleeps.", "90 s"),
        "hatch": ("02   /   DEWGULLET", "The hatchling is active at night, just like one of its parents.", "RHYTHM   0 / 1"),
        "teach": ("03   /   ALICE      ORUN", "Alice teaches it to water the herb beds.", "SKILL   01"),
        "mint": ("04   /   SPORE V3      RNA", "The birth record now identifies a unique Spore and RNA pair.", mint["txid"][:16]),
        "channel": ("05   /   MORPH", "Both parties sign the training record. Settlement updates RNA.", "RNA   03   /   "+settle["txid"][:10]),
        "sale": ("06   /   SALE      CKB DEVNET", f"Both homes are asleep. Bob buys the hatchling for {price:,} test CKB.", f"FEE   {fee:.2f} CKB"),
        "arrival": ("07   /   BOB      ORUN", "Bob takes over. Even an old save cannot give Alice control again.", purchase["txid"][:16]),
        "trail": ("08   /   BOB      NIGHT SHIFT", "On its first night shift, the hatchling heads for the spring.", "4.8x"),
        "spring": ("08   /   BOB      NIGHT SHIFT", "On its first night shift, the hatchling heads for the spring.", "4.8x"),
        "haul": ("09   /   BOB      NIGHT SHIFT", "It carries two units of water uphill along the repaired path.", "4.8x"),
        "pour": ("09   /   BOB      NIGHT SHIFT", "It carries two units of water uphill along the repaired path.", "4.8x"),
        "done": ("10   /   BOB      ORUN", "Both rows are watered. Same hatchling, same traits, same skills.", "WATER   2 / 2"),
    }



def growth_chapters(data):
    record, animal = data["registry"], data["assets"][0]
    steps = {row["step"]: row for row in data["transactions"]}
    mint, fund, sale, rest = record["receipts"]
    order = record["freeport"]
    if "wallet" in data:
        wallet = record["joyid"]
        if not (wallet["program"] == data["wallet"]["program"] and wallet["signed_groups"] == 4
                and wallet["settlement"] == "joyid-data2" and wallet["credentials"] == "public-p256-fixtures"
                and data["freeport_rejections"] == 8
                and sum(r["expected"] == "JoyID 11" for r in data["rejected"]) == 4):
            raise ValueError("missing JoyID wallet evidence")
    stale, challenge = steps["dewgullet_stale"], steps["dewgullet_challenge"]
    state = animal["progress"]
    balances = state["balances"]
    price = (balances[0] - 600 * 100_000_000) // 100_000_000
    if not (data["schema"] == "wildbound.growth.registry.v1" and record["profile"] == "MORPHMX2"
            and animal["source"] == "stable" and animal["offline_settlement"] and record["disputed"]
            and data["freeport_copies_checked"] == 2 and order["status"] == "sold"
            and order["settlement"] == sale["txid"] and order["funding"] == fund["txid"]
            and order["competing_buyers"] == 2 and order["hold_winners"] == 1
            and int(order["price"]) == price * 100_000_000 and order["market_fee"] == "0"
            and record["previously_taught"] is True and len(record["work"]) == 3 and record["delivered_after_rest"]
            and record["distinct_caretakers"] == 2 and record["joyid"]["approvals"] == 6
            and animal["paid"][2]["tx_hash"] == animal["paid"][3]["tx_hash"] == sale["txid"]
            and animal["rested"]["tx_hash"] == rest["txid"] and animal["after_rest"] == record["progress"]
            and state["owner"] == 1 and state["skill"] == "uphill_irrigation"
            and state["revision"] == 3 and state["sequence"] == 4
            and balances == [1600 * 100_000_000, 600 * 100_000_000]
            and stale["height"] < challenge["height"] <= int(sale["height"]) - 24
            and any(row["tx"] == sale["txid"] and row["witnesses_reused"] for row in data["reorgs"])):
        raise ValueError("expected a challenged, reconciled paid handover")
    for receipt, tag in zip((mint, fund, sale, rest), ("mint", "fund", "final", "rest")):
        row = steps["dewgullet_" + tag]
        if (row["tx"], row["block"]) != (receipt["txid"], receipt["block_hash"]):
            raise ValueError("registry and canonical chain disagree")
    trail = ("10   /   NIGHT SHIFT", "The hatchling heads for the spring.", "4.8x")
    haul = ("11   /   NIGHT SHIFT", "It carries two units of water back up the steps.", "4.8x")
    return {
        "parents": ("01   /   ALICE      ORUN", "A Dewgullet egg grows while Alice’s home sleeps.", "INCUBATION   90 s"),
        "hatch": ("02   /   HATCHING", "Alice trains the nocturnal hatchling before listing it.", "STAMINA   80"),
        "mint": ("03   /   SPORE V3", "Its birth record binds this individual to a single Spore.", mint["txid"][:16]),
        "race": ("04   /   FREEPORT", "Two buyers try to reserve it. Only one gets a hold.", "FIRST LISTING"),
        "listing": ("05   /   FREEPORT", "Alice cancels. Bob reserves the new listing.", "ORDER   "+order["id"][:8]),
        "channel": ("06   /   MORPH      SIGNED HISTORY", "Both players sign the irrigation record and the sale.", f"{price:,} TEST CKB"),
        "dispute": ("07   /   CHALLENGE      OPERATOR OFFLINE", "Bob replaces a stale claim with the latest signed record.", challenge["tx"][:16]),
        "sale": ("08   /   SETTLED      CKB DEVNET", "After 24 blocks, payment and ownership settle together.", sale["txid"][:16]),
        "arrival": ("09   /   BOB      ORUN", "Bob calls it home. Alice’s old save has lost control.", "RNA   03"),
        "trail": trail, "spring": trail, "haul": haul, "pour": haul,
        "done": ("12   /   HERB GARDEN", "One trip waters both rows. The learned skill survived the sale.", "WATER   2 / 2"),
        "rest": ("13   /   REST      RNA UPDATE", "Bob records the second job and a rest. The skill stays.",
                 f"STAMINA   {state['stamina']}  →  {animal['after_rest']['stamina']}"),
    }


def render(labels, chapters, ident, data):
    lines = ["""[Script Info]
ScriptType: v4.00+
PlayResX: 1440
PlayResY: 900
ScaledBorderAndShadow: yes
[V4+ Styles]
Format: Name,Fontname,Fontsize,PrimaryColour,SecondaryColour,OutlineColour,BackColour,Bold,Italic,Underline,StrikeOut,ScaleX,ScaleY,Spacing,Angle,BorderStyle,Outline,Shadow,Alignment,MarginL,MarginR,MarginV,Encoding
Style: Title,DejaVu Sans,41,&H00F7F8F7,&H0,&H0,&H0,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1
Style: Label,DejaVu Sans Mono,23,&H00C9E78E,&H0,&H0,&H0,-1,0,0,0,100,100,1,0,1,0,0,7,0,0,0,1
Style: Small,DejaVu Sans,25,&H00FCFBF4,&H0,&H500B1716,&H0,-1,0,0,0,100,100,1,0,1,1,0,7,0,0,0,1
[Events]
Format: Layer,Start,End,Style,Name,MarginL,MarginR,MarginV,Effect,Text"""]

    def line(start, end, style, position, text):
        lines.append(f"Dialogue: 0,{stamp(start)},{stamp(end)},{style},,0,0,0,,{{{position}}}{text}")

    line(0, len(labels), "Small", r"\pos(48,32)\fsp4", "WILDBOUND")
    tag = "AUTOMATED DEVNET REPLAY"
    if GROWTH and "wallet" in data:
        tag += "    /    TEST PASSKEYS"
    line(0, len(labels), "Small", r"\an9\pos(1392,32)", tag+"    /    "+str(ident)[:8].upper())
    badges = {}
    if GROWTH:
        receipt = {r["step"]: r for r in data["transactions"]}
        state = data["assets"][0]["progress"]
        seller, buyer = (v // 100_000_000 for v in state["balances"])
        stale = receipt["dewgullet_stale"]["height"]
        corrected = receipt["dewgullet_challenge"]["height"]
        badges = {
            "mint": ("NATIVE SPORE V3", "RNA revision 0", "One paired identity"),
            "race": ("ONE ORDER BOOK", "Buyers          2", "Holds           1"),
            "listing": ("SIGNED RESERVATION", "Price   1,000 test CKB", "Market fee      0"),
            "channel": ("BOTH PARTIES SIGNED", "Uphill irrigation", f"RNA revision {state['revision']}"),
            "dispute": ("SIGNED TURN   01  →  04", f"Stale claim     #{stale}", f"Challenge       #{corrected}"),
            "sale": ("PAYOUT  /  TEST CKB", f"Alice    {seller:>5,}  (+1,000)", f"Bob      {buyer:>5,}  (−1,000)"),
            "arrival": ("GLOBAL STABLE", "Caretaker   Bob", "Old save    Rejected"),
        }
        if "wallet" in data:
            badges["mint"] = ("JOYID LOCK  /  CKB-VM", "Spore + RNA", "P-256 signature")
            badges["channel"] = ("MORPH CHANNEL", "Two JoyID locks", "RNA revision 3")
            badges["rest"] = ("BUYER SIGNS", "Spore unchanged", "RNA revision 4")
            chapters["mint"] = ("03   /   SPORE V3      JOYID", "Alice signs for the hatchling with a test passkey.",
                                receipt["dewgullet_mint"]["tx"][:16])
        line(0, len(labels), "Label", r"\move(-1440,749,0,749)\an7\p1", "m 0 0 l 1440 0 1440 3 0 3")
    start = 0
    for name, items in groupby(labels):
        end = start + len(list(items))
        if name in badges:
            tag, first, second = badges[name]
            line(start, end, "Label", r"\pos(48,92)\an7\p1\c&H241A0D&\alpha&H25&\fad(140,120)",
                 "m 0 0 l 388 0 388 139 0 139")
            line(start, end, "Label", r"\pos(48,92)\an7\p1\fad(140,120)", "m 0 0 l 4 0 4 139 0 139")
            line(start, end, "Label", r"\pos(70,109)\fs21\fad(140,120)", tag)
            for i, text in enumerate((first, second)):
                line(start, end, "Label", rf"\pos(70,{145 + i*36})\fs26\c&HF7F8F7&\fad(140,120)", text)
        section, caption, detail = chapters[name]
        line(start, end, "Label", r"\pos(48,777)", section)
        line(start, end, "Title", r"\pos(46,812)", caption)
        line(start, end, "Label", r"\an9\pos(1392,777)", detail)
        start = end
    (ROOT / "cuts.ass").write_text("\n".join(lines)+"\n", encoding="utf8")


def main():
    labels = (ROOT / "shots/cuts.txt").read_text().splitlines()
    source = Path(GROWTH) if GROWTH else ROOT / "registry.json"
    captions(json.loads(source.read_text()), labels)
    divider = "0x354844" if GROWTH else "0x8ee7c9"
    subprocess.run([
        "ffmpeg", "-nostdin", "-v", "error", "-y", "-framerate", str(FPS), "-i", "shots/frame-%04d.png",
        "-frames:v", str(len(labels)), "-vf",
        "crop=1440:750:0:162,eq=gamma=1.23,pad=1440:900:0:0:color=0x102224,"
        f"drawbox=x=0:y=749:w=iw:h=2:color={divider}:t=fill,ass=cuts.ass",
        "-an", "-c:v", "libx264", "-preset", "fast", "-crf", "17", "-pix_fmt", "yuv420p",
        "-movflags", "+faststart", "night-delivery.tmp.mp4",
    ], check=True, cwd=ROOT)
    (ROOT / "night-delivery.tmp.mp4").replace(ROOT / "night-delivery.mp4")
    print(ROOT / "night-delivery.mp4")


if __name__ == "__main__":
    main()
