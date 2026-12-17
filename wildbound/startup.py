"""Paired process samples for the embedded server fixture and dedicated CLI."""
from hashlib import sha256
import json
import os
from pathlib import Path
import re
from statistics import median
import subprocess
import tempfile
from time import monotonic_ns
from uuid import uuid4


PHASES = ("ledger_open", "native_saves", "world", "relief", "drainage", "climate",
          "civilisation", "civ_naming", "civ_founding", "civ_locations", "civ_structures",
          "civ_connections", "civ_resources", "spots", "map", "lod", "rtsim")


# Pump House (112, 398) is world block (1136, 1137), in chunk (35, 35).
# A five-chunk view spans keys 30..40. The district begins at (32, 32).
BODY_KEYS = sorted((x, y) for x in range(30, 41) for y in range(30, 41)
                   if x < 32 or y < 32)


def solo_binary():
    build = subprocess.run(
        ["cargo", "test", "--locked", "-p", "wildbound-server", "--lib",
         "--no-default-features", "--features", "worldgen,simd,persistent_world",
         "--no-run", "--message-format=json"],
        check=True, stdout=subprocess.PIPE, text=True,
    )
    for line in build.stdout.splitlines():
        msg = json.loads(line)
        if msg.get("executable") and msg["target"]["name"] == "wildbound_server":
            return msg["executable"]
    raise RuntimeError("Missing server test binary")


def sample(args, env):
    start = monotonic_ns()
    # Keep asynchronous server logs on stdout separate from the trace stream.
    proc = subprocess.run(args, env=env, timeout=180, stdout=subprocess.DEVNULL,
                          stderr=subprocess.PIPE, text=True, check=True)
    result = {"process_lifetime_us": (monotonic_ns() - start) // 1000}
    body_keys = []
    # Never copy arbitrary server logs, identifiers or environment into evidence.
    for line in proc.stderr.splitlines():
        if not line.startswith("wildbound-startup "):
            continue
        fields = dict(word.split("=", 1) for word in line.split()[1:])
        name = fields["event"]
        if name in PHASES:
            result[name + "_us"] = int(fields["duration_us"])
        elif name == "body_chunk":
            body_keys.append((int(fields["x"]), int(fields["y"])))
        elif name in ("relief_read", "relief_publish"):
            result["relief_io_us"] = int(fields["duration_us"])
            result["relief_read"] = int(name == "relief_read")
        elif name == "economy_disabled":
            result["economy_disabled"] = True
        elif name == "economy":
            raise RuntimeError("Native economic history ran in Orun")
        elif name in ("server_ready", "first_server_chunk", "stream_ready"):
            result[name + "_us"] = int(fields["elapsed_us"])
        elif name == "chunks":
            result.update({k: int(fields[k]) for k in ("district", "body", "fallback")})
        elif name in ("native_cache", "native_fresh", "ancient_cache", "ancient_fresh"):
            result["cache_loaded"] = int(name.endswith("_cache"))
            result["body_plan"] = int(name.startswith("ancient_"))
    for k in (*PHASES, "server_ready", "first_server_chunk", "stream_ready"):
        if k + "_us" not in result:
            raise RuntimeError(f"Missing {k} in startup trace")
    if not result.get("economy_disabled"):
        raise RuntimeError("Missing Orun economy decision")
    if result.get("body_plan") != 1 or result.get("relief_read") != result["cache_loaded"]:
        raise RuntimeError("Missing or inconsistent Ancient cache trace")
    if (result.get("fallback") != 0 or result.get("district") != 81
            or result.get("body") != len(BODY_KEYS) or sorted(body_keys) != BODY_KEYS):
        raise RuntimeError(f"Unexpected Pump House coverage {result}, {sorted(body_keys)}")
    return result


def collect(mode, args, base):
    trials = {"cold": [], "warm": []}
    for _ in range(5):
        with tempfile.TemporaryDirectory(prefix="wildbound-sample-") as tmp:
            env = dict(base, TMPDIR=tmp, WILDBOUND_USERDATA=tmp)
            if mode == "solo_fixture":
                env["ORUN_STARTUP_FIXTURE"] = str(uuid4())
            else:
                env.update(ORUN_DATABASE=env["ORUN_TEST_DATABASE"],
                           ORUN_CAMPAIGN="sample_" + uuid4().hex,
                           ORUN_HOST_ID=str(uuid4()))
                config = Path(tmp) / "server/server_config"
                config.mkdir(parents=True)
                (config / "settings.ron").write_text(
                    '(orun:true, gameserver_protocols:[Tcp(address:"127.0.0.1:0")],'
                    'query_address:None, auth_server_address:None, max_players:4,'
                    'max_view_distance:Some(8))'
                )
                cli = Path(tmp) / "server-cli"
                cli.mkdir()
                (cli / "settings.ron").write_text('(web_address:"127.0.0.1:0")')
            for cache, rows in trials.items():
                row = sample(args, env)
                if row["cache_loaded"] != int(cache == "warm"):
                    raise RuntimeError(f"Unexpected cache decision for {mode} {cache}")
                print(mode, cache, row, flush=True)
                rows.append(row)
    summary = {}
    for cache, rows in trials.items():
        summary[cache] = {}
        for key in rows[0]:
            if key == "economy_disabled":
                summary[cache][key] = all(row[key] for row in rows)
                continue
            values = [row[key] for row in rows]
            summary[cache][key] = dict(min=min(values), median=median(values), max=max(values))
    return dict(samples=trials, summary=summary)


def digest(path):
    h = sha256()
    with open(path, "rb") as binary:
        for chunk in iter(lambda: binary.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    env = {k: v for k, v in os.environ.items()
           if not k.startswith("ORUN_") and k != "WILDBOUND_SIGNIN_ORIGIN"}
    dsn = os.environ.get("ORUN_TEST_DATABASE", "")
    if not re.fullmatch(r"host=/[^\s'\\]+( port=[0-9]+)? dbname=wildbound_test\w*", dsn):
        raise SystemExit("Use host=/local/socket [port=NNNN] dbname=wildbound_test... only")
    env.update(ORUN_TEST_DATABASE=dsn, WILDBOUND_STARTUP_TRACE="1")
    server = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "debug/wildbound-server"
    solo = solo_binary()
    result = {
        "revision": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
        "dirty": bool(subprocess.check_output(["git", "status", "--porcelain"])),
        "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "sha256": {"dedicated": digest(server), "solo_fixture": digest(solo),
                   "Cargo.lock": digest("Cargo.lock")},
        "cache": "New campaign and save, then reopen in a fresh process. OS caches and DB schema shared.",
        "verified_body_chunk_keys_xy": BODY_KEYS,
        "scope": "Developer server binaries at Pump House, view 5, no player or renderer.",
        "solo_fixture": collect("solo_fixture", [
            solo, "orun::solo::tests::embedded_server_starts_on_orun_with_a_distinct_admission_scope",
            "--ignored", "--exact", "--nocapture",
        ], env),
        "dedicated": collect("dedicated", [
            server, "--non-interactive", "bench", "--view-distance", "5", "--duration", "0",
        ], env),
    }
    out = Path("target/orun-evidence/startup") / f"{result['revision'][:10]}-{uuid4()}.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(result, indent=2) + "\n")
    print(out)


if __name__ == "__main__":
    main()
