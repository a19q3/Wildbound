"""Verify that invalid native walk evidence cannot replace a working report."""

import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest

ROOT = Path(__file__).resolve().parents[1]
PROBE = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug/orun_probe"
TRACES = ROOT / "target/orun-evidence/orun/walk"


class WalkReport(unittest.TestCase):
    def test_rejects_bad_recordings(self):
        with TemporaryDirectory() as tmp:
            directory = Path(tmp)
            report = directory / "walk.html"
            report.write_bytes(b"last good report")
            env = dict(os.environ, ORUN_WALK_DIR=tmp, ORUN_REPORT_PATH=str(report))
            files = ("orchard.json", "shortcuts.json", "arch.json")
            originals = {name: (TRACES / name).read_bytes() for name in files}

            def rejected():
                result = subprocess.run(
                    [PROBE], env=env, capture_output=True, text=True, timeout=10
                )
                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertIn("Error:", result.stderr)
                self.assertNotIn("panicked", result.stderr)
                self.assertFalse(result.stdout, "unexpected output before rejection")
                self.assertIn(name, result.stderr)
                self.assertEqual(report.read_bytes(), b"last good report")

            def change_package(trace):
                trace["package"][0] ^= 1

            def incomplete(trace):
                trace["legs"].pop()
                del trace["samples"][trace["legs"][-1]["end"] :]

            mutations = {
                "wrong package": change_package,
                "wrong seed": lambda t: t.update(seed=t["seed"] + 1),
                "no samples": lambda t: t["samples"].clear(),
                "missing frame": lambda t: t["samples"].pop(),
                "bad sample": lambda t: t["samples"][0].pop(),
                "gap": lambda t: t["legs"][1].update(begin=t["legs"][0]["end"] + 1),
                "overlap": lambda t: t["legs"][1].update(begin=t["legs"][0]["end"] - 1),
                "wrong order": lambda t: t["legs"].reverse(),
                "wrong overlay": lambda t: t["legs"][0].update(open=True),
                "wrong tread": lambda t: t["legs"][0].update(planked=True),
                "invalid clock": lambda t: t.update(tps=0),
                "empty route": lambda t: t["legs"].clear(),
                "missing last leg": incomplete,
            }
            def flatten_tread(trace):
                for sample in trace["samples"]:
                    if abs(sample[2] - 27545) < 5:
                        sample[2] = 27000

            for name in files:
                if name == "arch.json":
                    mutations["missing deck contact"] = flatten_tread
                for path, source in originals.items():
                    (directory / path).write_bytes(source)
                target = directory / name
                for label, mutate in mutations.items():
                    with self.subTest(file=name, case=label):
                        trace = json.loads(originals[name])
                        mutate(trace)
                        target.write_text(json.dumps(trace))
                        rejected()
                with self.subTest(file=name, case="malformed"):
                    target.write_bytes(b"{")
                    rejected()
                with self.subTest(file=name, case="missing"):
                    target.unlink()
                    rejected()


if __name__ == "__main__":
    unittest.main()
