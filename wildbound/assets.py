"""Inventory the development asset set and exercise a clean Linux installation."""
import argparse
from collections import defaultdict
import ctypes
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess as sp
import tempfile
import time

from startup import configure_dedicated, digest, sample

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/orun-evidence/assets"
BIN = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug"
NATIVE = "world/map/veloren_0_18_0_0.bin"
OBSOLETE = {"world/map/veloren_0_9_0_0.bin", "world/map/veloren_0_16_0_0.bin"}


def sources(*patterns):
    # Untracked editor files must not satisfy a packaged build dependency.
    paths = sp.check_output(["git", "ls-files", "-z", "--", *patterns])
    for name in os.fsdecode(paths).split("\0"):
        if name:
            path = Path(name)
            if path.is_symlink() or not path.is_file():
                raise RuntimeError(f"Missing tracked file or unexpected symlink {path}")
            yield path


def inventory():
    # Exact IDs are evidence for retention. Partial IDs, species selectors and
    # locale fallbacks can resolve at runtime, so absence never implies dead data.
    references = defaultdict(set)
    for src in sources("*.rs", "*.ron", "*.toml", "wildbound/play"):
        if src.parts[0] in ("docs", "vendor"):
            continue
        for key in re.findall(r'"([\w./-]+)"', re.sub(r"(?m)^\s*//.*$", "", src.read_text())):
            references[key].add(str(src))
    files = {}
    for name in OBSOLETE:
        refs = references[name] | references[name[:-4].replace("/", ".")]
        if refs:
            raise RuntimeError(f"Obsolete map is referenced by {refs}")
    for path in sorted(sources("assets")):
        name = path.relative_to("assets").as_posix()
        if name in OBSOLETE:
            continue
        with path.open("rb") as stream:
            if stream.read(40).startswith(b"version https://git-lfs"):
                raise RuntimeError(f"Materialize {path} before running")
        asset_id = name.rsplit(".", 1)[0].replace("/", ".")
        refs = references[asset_id] | references[name]
        # Item and figure tables use IDs relative to different loader roots.
        if asset_id.startswith("voxygen.voxel."):
            refs |= references[asset_id.removeprefix("voxygen.")]
            refs |= references[asset_id.removeprefix("voxygen.voxel.")]
        if path.suffix == ".ftl":
            locale = Path(*path.parts[:4]) / "_manifest.ron"
            if locale.is_file():
                refs.add(str(locale))
        files[name] = dict(bytes=path.stat().st_size, sha256=digest(path),
                           references=sorted(refs), opened=[])
    if not files[NATIVE]["references"]:
        raise RuntimeError("Missing native map reference")
    for key, origins in references.items():
        if not origins:
            continue
        if key.startswith("voxygen.audio.soundtrack.") and key.replace(".", "/") + ".ogg" not in files:
            raise RuntimeError(f"Missing {key} used by {origins}")
    return files


class Loads:
    """Record file opens below the staged root, including indirect selections."""

    def __init__(self, root):
        libc = ctypes.CDLL(None, use_errno=True)
        self.fd = libc.inotify_init1(os.O_NONBLOCK | os.O_CLOEXEC)
        if self.fd < 0:
            raise OSError(ctypes.get_errno(), "Cannot initialize inotify")
        self.dirs = {}
        for folder, _, _ in os.walk(root):
            wd = libc.inotify_add_watch(self.fd, os.fsencode(folder), 0x20)  # IN_OPEN
            if wd < 0:
                os.close(self.fd)
                raise OSError(ctypes.get_errno(), "Cannot watch staged assets")
            self.dirs[wd] = Path(folder).relative_to(root)

    def collect(self, files, label):
        opened = set()
        while True:
            try:
                buf = os.read(self.fd, 1 << 20)
            except BlockingIOError:
                break
            pos = 0
            while pos < len(buf):
                wd, mask, _, size = struct.unpack_from("iIII", buf, pos)
                pos += 16
                if mask & 0x4000:  # IN_Q_OVERFLOW
                    raise RuntimeError("Lost file open events")
                if not mask & 0x40000000:  # IN_ISDIR
                    name = os.fsdecode(buf[pos:pos + size].rstrip(b"\0"))
                    opened.add(str(self.dirs[wd] / name))
                pos += size
        if not opened:
            raise RuntimeError(f"{label} did not read any staged assets")
        for name in opened:
            files[name]["opened"].append(label)
        print(label, len(opened), "unique assets", flush=True)
        return opened


def desktop(env):
    # Run on a disposable X server. Capture only the child window.
    proc = sp.Popen(["./wildbound"], env=dict(env, RUST_LOG="error"))
    try:
        deadline = time.monotonic() + 90
        while time.monotonic() < deadline and proc.poll() is None:
            windows = sp.run(["xdotool", "search", "--all", "--onlyvisible", "--pid", str(proc.pid),
                              "--name", "^Wildbound$"], env=env,
                             stdout=sp.PIPE, stderr=sp.DEVNULL, text=True)
            if windows.stdout:
                window = windows.stdout.splitlines()[0]
                frame = OUT / "menu.png"
                sp.run(["import", "-window", window, frame], env=env, check=True, timeout=10)
                colors = sp.check_output(["identify", "-format", "%k", frame], timeout=10)
                if int(colors) > 256 and proc.poll() is None:
                    return
            time.sleep(1)
        raise RuntimeError(f"No rendered Wildbound window, exit status {proc.poll()}")
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except sp.TimeoutExpired:
            proc.kill()
            proc.wait()


def smoke(root, files):
    dsn = os.environ.get("ORUN_TEST_DATABASE", "")
    if not re.fullmatch(r"host=/[^\s'\\]+( port=[0-9]+)? dbname=wildbound_test\w*", dsn):
        raise SystemExit("Set ORUN_TEST_DATABASE to a local wildbound_test... socket database")
    for name in files:
        dest = root / "assets" / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile("assets/" + name, dest)
    binaries = {}
    for src in ("wildbound", "wildbound-server", "examples/world_generate_time"):
        exe = Path(shutil.copy(BIN / src, root))
        binaries[exe.name] = digest(exe)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("WILDBOUND_", "ORUN_"))}
    env.update(WILDBOUND_ASSETS=str(root / "assets"), WILDBOUND_USERDATA=str(root / "user"),
               TMPDIR=str(root), WGPU_BACKEND="vulkan", WINIT_UNIX_BACKEND="x11")
    env.pop("WAYLAND_DISPLAY", None)
    trace = Loads(root / "assets")
    try:
        os.chdir(root)
        desktop(env)
        menu = trace.collect(files, "desktop")
        if not any(name.startswith("voxygen/i18n/en/") for name in menu):
            raise RuntimeError("Menu did not load English resources")
        sp.run(["./world_generate_time"], env=env, check=True, timeout=180)
        if NATIVE not in trace.collect(files, "native"):
            raise RuntimeError("Native generation did not read the reference map")
        env["WILDBOUND_STARTUP_TRACE"] = "1"
        configure_dedicated(root / "user", env, dsn)
        timings = sample(["./wildbound-server", "--non-interactive", "bench", "--view-distance",
                          "5", "--duration", "0"], env)
        trace.collect(files, "orun")
        return dict(binaries=binaries, orun=timings)
    finally:
        os.close(trace.fd)
        os.chdir(ROOT)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--smoke", action="store_true", help="run under xvfb-run with a test database")
    args = parser.parse_args()
    os.chdir(ROOT)
    files = inventory()
    print(len(files), "files,", sum(entry["bytes"] for entry in files.values()), "bytes", flush=True)
    OUT.mkdir(parents=True, exist_ok=True)
    result = dict(files=files, lock=digest(ROOT / "Cargo.lock"),
                  revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"])))
    if args.smoke:
        with tempfile.TemporaryDirectory(prefix="wildbound-assets-") as tmp:
            result["runtime"] = smoke(Path(tmp), files)
    (OUT / "manifest.json").write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
