# Wildbound on Veloren

Wildbound development runs on `main`. Follow the [current build and JoyID instructions](../README.md) for Orun. The measurements below describe the original upstream snapshot.

The fork starts at [Veloren’s GitHub mirror](https://github.com/veloren/veloren/commit/ce3c52083a26a566dd252e30536ed70b21930aee). The matching [GitLab merge](https://gitlab.com/veloren/veloren/-/commit/d193e7ddfbada636fdba36e3c854a58d77318f66) has a different Git ID. The mirror stores the hydrated LFS files as ordinary blobs and disables Git filters in the last line of .gitattributes. Preserve the upstream licence, history and credits. No redistribution review or permission to release assets is recorded here.

## Verify the native base

For an optional audit of upstream provenance, fetch GitLab's history in a full checkout and run the comparison from the root. The output includes every LFS content digest. The verifier compares both pinned Git snapshots, including SHA-256 and byte length for every LFS object. Use a separate archive of the reference revision to verify the materialized files as well. The current product tree omits retired assets.

```sh
git fetch https://gitlab.com/veloren/veloren.git master
mkdir -p target/orun-evidence/native
ref=$(mktemp -d)
git archive ce3c52083a26a566dd252e30536ed70b21930aee | tar -x -C "$ref"
python3 wildbound/verify.py --reference "$ref" >target/orun-evidence/native/parity.json
```

The Linux baseline used unmodified source at `ce3c52083a26a566dd252e30536ed70b21930aee`, 18,666 reachable commits, asset tree `779fb670d464ba1344c4f715f8c46d6dc2ebd47c` and 6,382 verified LFS files. Rust 1.98.0-nightly (654079540) is pinned by rust-toolchain. Build with CMake, a C++ compiler, LLD and the upstream Linux dependencies. A first build stopped when shaderc could not find CMake. The warm retry using CMake 3.31.6 took 167 seconds.

```sh
RUSTFLAGS='-C link-arg=-fuse-ld=lld' CARGO_BUILD_JOBS=14 cargo build --locked \
  --no-default-features -p veloren-voxygen -p veloren-server-cli \
  --features veloren-voxygen/simd,veloren-voxygen/shaderc-from-source,veloren-server-cli/default \
  --bin veloren-server-cli --bin veloren-voxygen
```

## Baseline run, 17 December 2026

This upstream baseline used separate, fresh VELOREN_USERDATA directories for the server and each Voxygen client. Both local test accounts started in the same town on the default map, with a loopback TCP listener, no query listener and no external authentication. The measured run used Vulkan on a Radeon RX 9070 XT, two isolated 1280 × 720 Gamescope sessions, view distance 5 and a 40 fps cap. Open F3. Hold S for four seconds, release, then hold W for four seconds. Record both windows. Stop only the guest, launch again with their existing directory, select the saved character and enter the same server.

| Diagnostic | Host Y | Visitor Y | Native chunk row |
| --- | ---: | ---: | ---: |
| Start | 13136 | 13136 | 410 |
| Turn | 13113 | 13114 | 409 |
| Return | 13160 | 13161 | 411 |
| Visitor rejoined | 13160 | 13136 | 411 and 410 |

The native save returned the guest to their waypoint. Coordinates are readings from the debug HUD. The server recorded three handshakes. The local recording under target/orun-evidence/native/two-clients.mp4 is 13 seconds at 20 fps. It covers the movement test. The character selector and return are separate captures. This test precedes all district edits.

Keep test saves, recordings, private source references and campaign material out of Git. Use fresh campaign saves. No legacy session, wallet state, observer or payment capability is imported.

## Orun entry baseline, 17 December 2026

The pre-entry build used commit `d9282fb7d32d930eda6f6ea89ed1033b1607c40b` from a Git archive and an empty Cargo target on Linux x86-64. The workstation used an AMD Ryzen 9 7950X3D, the pinned Rust nightly, 14 Cargo jobs, LLD and the existing sccache. Build time excludes extraction, feature inspection and packaging.

```sh
export RUSTFLAGS='-C link-arg=-fuse-ld=lld' CARGO_BUILD_JOBS=14
cargo build --locked --release --no-default-features \
  -p wildbound-voxygen -p wildbound-server-cli -p wildbound-client \
  --features wildbound-voxygen/simd,wildbound-voxygen/singleplayer,wildbound-voxygen/shaderc-from-source,wildbound-server-cli/default \
  --bin wildbound-server --bin wildbound --bin keeper_account
```

The build took 505.083 seconds. The graph for each binary includes transitive build dependencies. Shared packages count once within each root.

| Binary | Package IDs | Before stripping, bytes | After llvm-strip, bytes |
| --- | ---: | ---: | ---: |
| Desktop | 614 | 246728496 | 67953264 |
| Dedicated | 442 | 163350240 | 36117232 |
| Developer account helper | 301 | 8202304 | 2943200 |

A tar archive of the two stripped game executables compressed with single-threaded zstd at level 9 measured 33630034 bytes. Assets, source, attribution and the helper are outside that measurement. The baseline retained world generation, RTSim, persistent terrain and query types. Both executables linked query code. Room configuration disabled its listener. The server imports protocol types in `server/src/lib.rs` and records query counters through `server/src/metrics.rs` and `server/src/sys/metrics.rs`.

Five isolated dedicated processes each opened a new campaign and native save. After graceful shutdown, a second process reopened each pair. The PostgreSQL schema, OS caches and map asset were shared. Wall time from process creation to the ready log, sampled every 5 ms, had a median of 5.555 s (5.350–6.465) for new saves and 5.152 s (5.073–5.261) for reopens. No client joined. Keep these figures separate from the later developer sampler, which includes a view-distance workload.
