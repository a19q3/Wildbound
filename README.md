# Wildbound

A co-operative voxel adventure on Orun. This development branch is a direct fork of Veloren. It keeps the native Voxygen renderer, ECS, network streams, world generation and character persistence. The [project history](wildbound/README.md) records the pinned baseline and the separate two-client smoke test.

## Local playtest

Linux development requires the pinned Rust toolchain, PostgreSQL, LLD, CMake, a C++ compiler and the native graphics, audio and input libraries. Use a dedicated database accessible to your local account. The database role must be able to create tables. The local profile uses loopback addresses and isolated names. Do not expose these playtest accounts over a public network.

```sh
./wildbound/play build
./wildbound/play probe
createdb wildbound_orun
export ORUN_DATABASE='host=/var/run/postgresql dbname=wildbound_orun'
./wildbound/play server
```

In separate terminals run `./wildbound/play host` and then `./wildbound/play visitor`. On first launch select Multiplayer, confirm the prefilled local name, create a character and enter the world. Wait until the host joins before starting the visitor. Each seat has its own settings. The server reads the database connection from its environment. Clients have no database access.

Follow the path north from the pump. At the orchard crossing, use Interact (default E) to fell the tree. The shared timber display is independent of the native bag. Pressing Interact twice or racing a second player must never grant a second yield. Use the server's normal shutdown to save the room. Restart the same campaign and reconnect the host first.

The default campaign is `orchard`. Set `ORUN_CAMPAIGN` consistently in all three terminals to choose a new campaign. Use a fresh data directory and a new campaign for each incompatible district revision. Do not point these tools at prototype saves. Set `ORUN_TRACE=1` on the test server for timing, route and position traces. Traces and local saves stay outside Git.

## Source and attribution

Wildbound modifies the [pinned upstream](https://github.com/veloren/veloren/commit/ce3c52083a26a566dd252e30536ed70b21930aee) under [GPL-3.0-or-later](LICENSE). See the [upstream README](docs/upstream/README.md), [change history](docs/upstream/CHANGELOG.md), [asset credits](assets/credits.ron) and [third-party notices](vendor/README.md). The old prototype remains on its own branch. Cargo uses local copies of the original Git dependencies and the locked registry packages. The upstream repositories are needed only to recheck provenance or review a merge.

This branch is development source. Binary packaging, third-party redistribution review and wider playtesting are pending. The ordinary playtest uses no wallet or payment service.
