# PLUGIN.NETBOX delivery

← [Publishing](INDEX.md) · [Repo README](../../README.md)

## Built

No Dockerfile here. `netbox-agent`, `netbox-sync` and `netbox-cli` are compiled into the shared plugin
image `apk-plugins:local` from the `DISCOVERY.Engine/SRC` workspace:

```sh
docker build -f PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile --target plugins -t apk-plugins:local .
```

## Tested

By hand: `cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-netbox` (70 tests, 2026-10-31). At run
time the runner answers `outgoing/selftest_run` for module `netbox`. `netbox-sync --dry-run` is the
rehearsal before any write.

## Shipped

`Docker/docker-compose.yml` (two services extending `plugin-bridge` in
`DISCOVERY.Engine/Docker/plugin-base.yml`) is `include:`d into compose project `apk-audio`.
`Plugin-NETBOX` starts on nodes whose roles include `vendors`; `Plugin-NETBOX-Sync` only when
`netbox-sync` is named, and runs once. DockTor's `PODS/POD.manager/MANAGER.Docktor/K8/up-stack.sh`
rebuilds one stack. Output lands on the broker and in NetBox; there is no live URL of its own.

## Not automated

* CI: `.github/workflows/ci.yml` runs the SDK `plugin-ci.yml@sdk-v0.9` on push/PR — red on GitHub until the repository secret `APK_DEPS_TOKEN` is set (the crate links the private LIB.MAC_LOOKUP (`maclookup-v0.3.0`); the 2026-10-31 run fails `cargo test` at `could not read Username`) — needs owner; in the monorepo, the `cargo test` line above.
* Tokens (`NETBOX_API_TOKEN`, `NETBOX_API_TOKEN_WRITE`) are set by hand in the environment.
* `netbox-sync` is never scheduled: someone runs it.
* No registry: the image is built on each node.

## Delivered from the 2026-10-30 audit

PLUGIN.NETBOX is part of the shared plugin image (`apk-plugins:local`, built from the DISCOVERY.Engine workspace) and of compose project `apk-audio` via the engine's `include:`. Verified with `cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-netbox` (70 passed) and `COMPOSE_PROFILES=vendors|netbox-sync docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.NETBOX/Docker/docker-compose.yml config -q` plus the engine aggregator `config -q` (all ok).

- **NetBox fields → APK names, one table** — `src/dcim.rs` now holds `STATUS_FIELDS`, `SITE_FIELDS`, `RACK_FIELDS`, `ADDRESS_FIELDS`, `DEVICE_FIELDS` (collected in `TABLES`), each row `(apkName, Source)`, applied by one `translate()`; the hand-written `json!` per collection and the `nested_*` helpers are gone. Golden tests per collection (`golden_status/site/rack/ip_address/device`) pin the whole bus document from a raw NetBox 4.7 row, and `every_bus_name_is_apk_owned_and_unique` keeps NetBox spellings off the bus. Bus key names are unchanged (no consumer to migrate; none found outside this repo).
- **No hard-coded sibling path / stale lib.rs path** — `config.ini` has no `stack =` path (the stack is named `DATABASE.server.NETBOX`); `lib.rs`, `Cargo.toml` and `api.rs` comments now cite `PODS/POD.database/DATABASE.server.NETBOX`, not `APK:PODS/…`/`Server:Netbox`.
- **NetBox address from `$NETBOX_URL`, else config.ini (W07 handoff)** — new `src/settings.rs`: `--netbox` → `$NETBOX_URL` → `config.ini [netbox] base_url = http://Netbox-App:8080`; `api::DEFAULT_BASE` (which restated the host port 8082) is deleted, and compose passes `NETBOX_URL: ${APK_NETBOX_URL:-}` instead of restating a default on the command line. Tested by `settings::tests`.
- **Supported NetBox version range** — `config.ini supported_min = 4.0.0`, `supported_below = 5.0.0`; `netbox-agent` checks `/api/status/` each poll (`judge_version`), writes `supported`/`supportedRange` into the `status` leaf and reports an out-of-range or unreadable version as `partial` with the reason on `Agent/state`. Tested by `settings::tests::versions_compare_by_number_not_by_text` and friends.
- **One MQTT client constructor** — `agent.rs` and `sync_main.rs` both build their session with `apk_plugin_runner::session::Session` (unique client id, bench credentials, keep-alive; the agent's will via `.last_will`, its drain via `session::paced`). Standalone build needed the next SDK tag at the time (runner `session` module was new); since `sdk-v0.7` it builds standalone (last bullet).
- **Dated connection audit moved out of SRC** — `git mv` to `Documentation/🔍Audits/2026-09-07-every-way-this-repository-connects-to-netbox.md`, subject paths rewritten to the current tree with a header saying what moved.
- **CI pinned** — `.github/workflows/ci.yml` used `plugin-ci.yml@sdk-v0.5` (since re-pinned to `sdk-v0.7`).
- **Compose volumes from the owner** — the copied `apk-audio-logs`/`mac-lookup-cache` block is replaced by `include: ../../../DISCOVERY.Engine/Docker/plugin-volumes.yml` (standalone plugin-ci needed the next SDK tag to carry that file; `sdk-v0.7` carries `docker/plugin-volumes.yml`).
- **Compose `extends` of plugin-base.yml** — Kept by design: the house plugin pattern (image, capability floor, broker variables and healthcheck declared once by the engine); written down in PRINCIPLES.md.
- **LIB.MAC_LOOKUP pinned by tag** — `apkaudio-maclookup` moved from `rev = "7ba39dd…"` to `tag = "maclookup-v0.2.0"` (published 2026-10-31), so a standalone build gets the shared multi-writer cache and the typed `Mac`; the workspace keeps resolving it through the engine `[patch]`. Verified: workspace `cargo test -p` and a standalone clean copy (no local `[patch]`, tags fetched from GitHub) both pass.
- **SDK pins at `sdk-v0.7`** — runner, contracts and `plugin-ci.yml` (the peer session's re-pin, carried in this commit). Verified 2026-10-31: `git archive HEAD` alone, `cargo test --all-targets` against GitHub — 70 pass; plugin-ci's compose step reproduced (`plugin-base.yml` + `plugin-volumes.yml` from `sdk-v0.7`, `docker compose config -q`) passes. On GitHub the CI is red on GitHub until the repository secret `APK_DEPS_TOKEN` is set (the crate links the private LIB.MAC_LOOKUP (`maclookup-v0.2.0`); the 2026-10-31 run fails `cargo test` at `could not read Username`) — needs owner.
- **SDK `sdk-v0.9`** (PLAN-3432.01) — `SRC/apkaudio-netbox/Cargo.toml` takes the SDK at `tag = "sdk-v0.9"`; `.github/workflows/ci.yml` calls `plugin-ci.yml@sdk-v0.9`; LIB.MAC_LOOKUP at `maclookup-v0.3.0` (each released on `sdk-v0.9`). Verified 2026-10-31: the tree alone (`git archive`, no `.cargo` patch) against GitHub, `cargo test --workspace --locked` in `SRC/apkaudio-netbox` — 70 pass; one `apkaudio-contracts` in the lock.

## Delivered 2026-11-11 – 2026-11-12

From this repository's own commits (the commit message is the record):

- pin sdk-v2.4 and the providers re-released on it (ROAD-3731: contracts 2.4.0 published) (`1ea3bf3`)
- ROAD-3731: error/warn prints go through apk_plugin_runner::elog! (11 lines) so they reach System/Log/<token>/<level> (`31c3861`)
- wiki: lanes, README and smoke result refreshed (wiki.py + smoke.py) (`2f18525`)
- sync.rs: inline tests moved to sync/tests.rs (ROAD-3758) (`4920ecf`)

## Releases
- **Released `2.0.0`, tag `v2.0.0`** (2026-11-01, ROAD-3452, the owner's V2) — on `sdk-v2.0` (contracts 2.0.0); every manifest says 2.0.0; GitHub release `v2.0.0`.
