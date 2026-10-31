# 🔍 Architecture audit — PLUGIN.NETBOX (2026-10-30)

Audited against the APK.audio multi-repo architecture standard: coupling, boundaries, duplication, contracts.
← [Audits](INDEX.md) · Improvements: [🛣Roadmap/IMPROVEMENTS.md](../%F0%9F%9B%A3Roadmap/IMPROVEMENTS.md)

## Bounded context
The NetBox DCIM bridge: `netbox-agent` reads a closed set of NetBox collections and publishes them retained on the bus; `netbox-sync` (one-shot, write token) creates discovered devices in NetBox; `netbox-cli` for health/inspection. Rust, ~3.9 k lines in `SRC/apkaudio-netbox/src/` (11 modules). Sampled: `Cargo.toml`, `config.ini`, compose, CI, `lib.rs`, `api.rs`, `dcim.rs`, `publish.rs`, `discovered.rs`, `agent.rs`, `sync_main.rs` headers, test inventory, and the 2026-09-07 connection audit (since moved to this folder).

## Context map
| Talks to | How (topic / endpoint / file / import) | Relationship |
|---|---|---|
| NetBox REST API (DATABASE.server.NETBOX) | `ureq` in `api.rs` only; token from `NETBOX_API_TOKEN` / `_WRITE` | Anti-Corruption Layer (`api.rs` + `dcim.rs`) |
| Bus (publish) | retained `APK.audio/System/Protocols/netbox/Device/{host}/…` (`publish.rs`) | Published Language |
| Bus (read, sync) | `APK.audio/Discovery/+/+`, `APK.audio/System/Protocols/+/Device/#` (`discovered.rs:47-48`), presence via `apkaudio_contracts::discovery_presence` | Customer of the bus contract |
| APK.plugin.SDK / LIB.MAC_LOOKUP | git deps `sdk-v0.5` / pinned `rev` | Customer (versioned) |
| DISCOVERY.Engine | compose `extends: …/plugin-base.yml` + `include: …/plugin-volumes.yml` (house plugin pattern, kept by design) | Customer |
| DATABASE.server.NETBOX | `Netbox-App:8080` (`config.ini base_url`, overridable by `$NETBOX_URL`); stack named, not pathed | Customer (its `api_contract.json` pins the fields read) |

## Scorecard
| Category | Score (0–3) | Finding |
|---|---|---|
| Coupling & Cohesion | 3 | Code is self-contained; the NetBox address is one setting (`settings.rs`), no sibling path in config; compose `extends`/`include:` the engine's base files (house pattern, kept by design). |
| Boundary Integrity | 3 | ureq confined to `api.rs`; `dcim.rs` `TABLES` renames every kept NetBox field to an APK name, golden-tested; topic grammar pure in `publish.rs`. |
| Duplication Control | 3 | Contracts' presence and sanitiser; both MQTT sessions from the runner's `Session`. |
| Testing & Contracts | 3 | 70 tests incl. golden documents per collection and topic-grammar tests; supported NetBox range checked from `/api/status/` each poll; SDK CI pinned to `@sdk-v0.5`. |
| Change management | 3 | Supported range in `config.ini`, verdict on `Agent/state`; the dated 2026-09-07 audit moved into the wiki with current paths. |
Score key: 3 meets the standard · 2 minor gaps · 1 significant gaps · 0 absent / violated.

## Findings
1. **Good — the adapter is real.** Only `src/api.rs` touches `ureq` (`api.rs:171` `http: ureq::Agent`), with typed `Unreachable` vs `Refused` errors; `dcim.rs` owns a closed `COLLECTIONS` set so an added NetBox plugin cannot grow a retained payload.
2. **Good — read/write split by role and token.** `netbox-sync` is a separate one-shot (`restart: "no"`, profile `netbox-sync`) that needs `NETBOX_API_TOKEN_WRITE`; `publish.rs` header: "NOTHING HERE WRITES TO NETBOX".
3. **Good — shared contract, not a fork.** `discovered.rs:36` imports `apkaudio_contracts::discovery_presence` rather than restating it.

All other findings were delivered on 2026-10-30 — see [🌍Publishing/DELIVERY.md](../%F0%9F%8C%8DPublishing/DELIVERY.md).
4. **Open — Needs owner: LIB.MAC_LOOKUP tag.** `apkaudio-maclookup` is pinned by `rev = 7ba39dd…`; repin to `tag = "maclookup-v0.2.0"` once the owner pushes LIB.MAC_LOOKUP and publishes the tag (W03 handoff).
