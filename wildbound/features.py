"""Check Cargo's resolved desktop and dedicated profiles without linking."""
import json
from pathlib import Path
import subprocess

FEATURES = {
    "default": [],
    "publish": ["--no-default-features", "--features",
                "wildbound-voxygen/default-publish,wildbound-server-cli/default-publish"],
}
DEVELOPER_ONLY = {
    "hot-reloading", "egui-ui", "hot-site", "hot-anim",
    "hot-egui", "hot-agent", "bin_cmd_doc_gen", "bin_img_export",
}


def check(graph):
    units = graph["units"]
    products = {units[i]["target"]["name"] for i in graph["roots"]
                if "bin" in units[i]["target"]["kind"]}
    if products != {"wildbound", "wildbound-server"}:
        raise SystemExit(f"Unexpected product binaries {sorted(products)}")
    # The union of Cargo units can hide a missing simulator in one binary.
    for root in graph["roots"]:
        target = units[root]["target"]
        if "bin" not in target["kind"]:
            continue
        visited = set()
        queue = [root]
        while queue:
            index = queue.pop()
            if index in visited:
                continue
            visited.add(index)
            queue.extend(dep["index"] for dep in units[index]["dependencies"])
        if not any(units[i]["target"]["name"] == "wildbound_rtsim" for i in visited):
            raise SystemExit(f"Missing RTSim in {target['name']}")
    native = set()
    for unit in units:
        name = unit["target"]["name"]
        features = set(unit["features"])
        if name.startswith("wildbound") and features & DEVELOPER_ONLY:
            raise SystemExit(f"{name} enables {sorted(features & DEVELOPER_ONLY)}")
        if name == "wildbound_server" and "worldgen" not in features:
            raise SystemExit("Missing server world generation")
        if name == "wildbound_voxygen" and "singleplayer" not in features:
            raise SystemExit("Missing embedded server")
        native.add(name)
    retired = {"wildbound_query_server", "discord_sdk", "wasmtime", "wasmtime_wasi"} & native
    if retired:
        raise SystemExit(f"Retired dependencies {sorted(retired)}")
    missing = {"wildbound_world", "wildbound_server", "wildbound_voxygen",
               "wildbound_rtsim"} - native
    if missing:
        raise SystemExit(f"Missing native components {sorted(missing)}")


def main():
    dest = Path("target/orun-evidence/features")
    dest.mkdir(exist_ok=True, parents=True)
    for profile, flags in FEATURES.items():
        raw = subprocess.check_output([
            "cargo", "build", "--locked", "--release", "-p", "wildbound-voxygen",
            "-p", "wildbound-server-cli", *flags, "-Z", "unstable-options", "--unit-graph",
        ])
        graph = json.loads(raw)
        check(graph)
        (dest / f"{profile}.json").write_bytes(raw)
        print(profile, len(graph["units"]), "units, client and server with native generation")


if __name__ == "__main__":
    main()
