"""Pin the public testnet JoyID program and its libraries for local CKB-VM.
Only the immutable program bytes cross networks. No wallet input leaves the host.
"""

import json
import os
import subprocess
import tempfile
from pathlib import Path

from chain import CKB, IMMUTABLE, ckb, check, hx, output, raw, script, script_hash

# Testnet dep group 952c690b at output zero. The development chain's
# standard secp group already supplies the 1 MiB lookup table.
GROUP = "0x952c690b8547dea50bfc5dbbf291120fd3a5e1b74af80f0dbaa2db2eb6a01888"
TYPE = "0xd23761b364210735c19c60561d213fb3beae2fd6172743719eff6920e020baac"
PROGRAMS = (
    ("862537e61bfb73ce065ec7e7b3a5807d36cf2fdc9d41a215e265ddcfd51fcd8a", 0,
     "7821abbf9119f9accc9ba81c4f5d90b69afc4efeaf5886ecf31b2198b10806b7"),
    ("05836e21a7f08cc0eb9492ce457f22108ee9a1ce83487a5a44c5fd2c46068c30", 1,
     "a99185a834ba16beb27f9bd4e848ac333e6078bf5de5873f6618c67d91f97c9f"),
    ("05836e21a7f08cc0eb9492ce457f22108ee9a1ce83487a5a44c5fd2c46068c30", 2,
     "497beeb6346d53dc7217231e7de9749a1e163973e1227976117c3ebea82ae9e8"),
    ("f2c9dbfe7438a8c622558da8fa912d36755271ea469d3a25cb8d3373d35c8638", 1,
     "b511b5400d7adc48c027b513e22d6ebd058519b2f128c9562b1e6a7ba36dfe84"),
    ("95ecf9b41701b45d431657a67bbfa3f07ef7ceb53bf87097f3674e1a4a19ce62", 1,
     "be1a3fd8ce6b89f05c9016e2d507d34d424adc54733d3ccffba109b0db61d65b"),
    ("8b3255491f3c4dcc1cfca33d5c6bcaec5409efe4bbda243900f9580c47e0242e", 1,
     "a638f65f650bdac13bf91134ed7eec8feded1dac5e6add9e26cf658b2a693066"),
)
CODE = "0x" + PROGRAMS[0][2]


def fetch(txid):
    body = json.dumps(dict(jsonrpc="2.0", method="get_transaction", params=["0x" + txid], id=1))
    for host in ("testnet.ckb.dev", "testnet.ckbapp.dev"):
        try:
            response = subprocess.check_output([
                "curl", "--fail", "--silent", "--show-error", "--max-time", "20", "--max-filesize", "4000000",
                "-H", "Content-Type: application/json", "--data", body, "https://" + host,
            ])
            result = json.loads(response)["result"]
            tx = result["transaction"]
            check(result["tx_status"]["status"] == "committed" and tx["hash"] == "0x" + txid,
                  "unexpected JoyID deployment")
            return tx
        except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError):
            continue
    raise RuntimeError("could not read JoyID program " + txid)


def programs():
    cache = Path(os.environ["SPORE_TARGET"]).parent / "joyid"
    cache.mkdir(parents=True, exist_ok=True)
    loaded = {}
    for txid, index, digest in PROGRAMS:
        path = cache / digest
        if path.exists():
            data = path.read_bytes()
        else:
            if txid not in loaded:
                loaded[txid] = fetch(txid)
            tx = loaded[txid]
            if index == 0:
                check(script_hash(tx["outputs"][index]["type"]) == TYPE, "wrong testnet lock Type")
            data = raw(tx["outputs_data"][index])
        check(ckb(data).hex() == digest, "JoyID program hash mismatch")
        if not path.exists():
            with tempfile.NamedTemporaryFile(dir=cache, delete=False) as f:
                f.write(data)
            Path(f.name).replace(path)
        yield output((len(data) + 128) * CKB, IMMUTABLE, data=hx(data))


def driver(op, **values):
    tool = Path(__file__).resolve().parents[2] / "signin/spore/passkey-driver.js"
    return json.loads(subprocess.check_output(["node", tool], input=json.dumps(dict(op=op, **values)),
                                              text=True, timeout=15))


def wallets():
    return [script(CODE, raw(arg), "data2") for arg in driver("accounts")]
