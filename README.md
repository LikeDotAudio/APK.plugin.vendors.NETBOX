# APK:plugin:NETBOX

**Documentation:** [Manual](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/MANUAL.md) · [Contracts](Documentation/%F0%9F%A4%9DStandards%20and%20Protocols/CONTRACTS.md) · [Character](Documentation/%F0%9F%8F%9BPhilosophy/CHARACTER.md) · [Development ideas](Documentation/%F0%9F%92%A1Notes%20and%20Ideas/DEVELOPMENT-IDEAS.md)

NetBox — the DCIM agent, plus the opt-in bus-to-NetBox sync.

**Wiki:** [Documentation/README.md](Documentation/README.md) — principles, architecture, delivery.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: both services `extends:` the `plugin-bridge` service in `PODS/POD.THICK/DISCOVERY.Engine/Docker/plugin-base.yml` and run binaries from the shared `apk-plugins:local` image (target `plugins` of `DISCOVERY.Engine/Docker/Dockerfile`) |
| **Containers** | `Plugin-NETBOX` (`netbox-agent`, profile `vendors`) and `Plugin-NETBOX-Sync` (`netbox-sync --daemon`, profile `netbox-sync`, `restart: on-failure`, healthcheck disabled); compose project `apk-audio`, bridge network `apk-audio_default` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.vendors.NETBOX.git) — crate `apkaudio-netbox` in `SRC/apkaudio-netbox` (a member of the `DISCOVERY.Engine/SRC` workspace), bins `netbox-agent`, `netbox-sync`, `netbox-cli` |
| **Talks to** | the broker; NetBox's REST API — by default `http://Netbox-App:8080` (`APK_NETBOX_URL`), the `Netbox-App` container of `PODS/POD.database/DATABASE.server.NETBOX`, which shares `apk-audio_default`. Unicast HTTP only, hence the bridge network |
| **Module token** | `netbox` |

The tokens come from the environment, never from a default in code. Moved into its own container by PLAN-3316.01.

## The three binaries — one library, two keys

`src/lib.rs` holds one HTTP client (`api`), what the collections mean (`dcim`),
the topic grammar (`publish`), and the mapping from a discovered device to a
NetBox device (`sync`, with `discovered` doing the join). `api`, `dcim` and
`publish` **read**; only `sync` **writes**, and the two halves use different
credentials: the read key answers 403 to a POST, so the agent cannot write
however its code changes.

| Bin | File | Key | Does |
|---|---|---|---|
| `netbox-agent [--netbox URL] [--interval 60] [--limit 50] [--once] [--broker H --broker-port N]` | `src/agent.rs` | `NETBOX_API_TOKEN`, else `NETBOX_API_TOKEN_READ` | polls NetBox every 60 s and publishes it, retained; calls `apk_plugin_runner::tick()` every pass (and every 30 s of the wait), so a wedged poll trips the runner's stall exit. On `apk_plugin_runner::serve` (broker from `MQTT_HOST`/`MQTT_PORT`); `--once` polls once without the runner, using `--broker`/`--broker-port`, else the same `MQTT_HOST`/`MQTT_PORT` |
| `netbox-sync [--netbox URL] [--broker H] [--broker-port N] [--site "APK Bench"] [--settle 3] [--deadline 60] [--dry-run] [--protocol P] [--skip-protocol P,…] [--skip-without-token] [--daemon] [--interval 10]` | `src/sync_main.rs` | `NETBOX_API_TOKEN_WRITE` | subscribes to every presence document (`APK.audio/Discovery/+/+`) and the identity leaves beside them, drains the retained backlog (stops `--settle` s after the last retained message, or at `--deadline`), writes each device into NetBox, prints a summary and exits. Broker from `--broker`/`--broker-port`, else `MQTT_HOST`/`MQTT_PORT`; broker errors are paced by `broker_backoff::Backoff`, never past `--deadline`. Never deletes or retires a device. Not on the runner |
| `netbox-cli [--netbox URL] [--limit 50] alive\|status\|inventory\|devices\|sites\|racks\|ips\|get <path>` | `src/main.rs` | read key (`alive` needs none) | one question, JSON to stdout |
| `netbox-cli health` | `src/main.rs`, `src/health.rs` | none | the `Plugin-NETBOX` healthcheck: exit 0 while `netbox-agent`'s last poll found NetBox answering |

## What `netbox-agent` publishes

`APK.audio/System/Protocols/netbox/Device/{host}/{leaf}`, every leaf retained,
`{host}` being the NetBox base URL through `sanitize_segment`:

| Leaf | Needs a token | Payload |
|---|---|---|
| `state` | no | `reachable` / `credentialled` — published even with no token, so a healthy stack never looks dead |
| `status` | yes | NetBox version, plugins, rq workers |
| `inventory` | yes | count per collection — a `0` is a complete read of an empty inventory |
| `devices` | yes | the device rows, `--limit` per page (for displays) |
| `index` | yes | EVERY device as `[id, name]` (NetBox `fields=id,name`, up to 1000): what the NMOS bridge joins on |

Each payload wears `publish::envelope` (host, leaf, timestamp, data). Its own
`APK.audio/System/Protocols/netbox/Agent/state` carries a last will of
`unavailable`. The runner adds `config`, `status`, `host`, `incoming/…` and
`outgoing/selftest` under `APK.audio/System/Protocols/netbox/`.

A NetBox that is down is a fact the agent publishes (`reachable: false`), not a
reason to exit.

## Configuration

`SRC/apkaudio-netbox/config.ini` (`[netbox]`) is compiled into every binary
(`src/settings.rs`) and published by the runner, retained, at
`APK.audio/System/Protocols/netbox/config`. It carries `enabled`,
`topic_publish`, `base_url` (the default NetBox address, `http://Netbox-App:8080`
on the compose network) and `supported_min`/`supported_below` (the NetBox
versions the field table was measured against — the agent checks
`/api/status/` every poll and reports an out-of-range NetBox as `partial` on
`Agent/state`, `supported: false` in the `status` leaf). Every key is read by code.

Which NetBox, and which credential, live here instead:

- **The stack** is `DATABASE.server.NETBOX` (`PODS/POD.database/`; DockTor resolves
  it by name). The NetBox address is `--netbox`, else `$NETBOX_URL`, else
  `config.ini base_url`. The host port is that stack's compose `ports:` line and
  is restated nowhere here: a shell run on the host exports
  `NETBOX_URL=http://127.0.0.1:<port>`.
- **The read token** is the environment variable `NETBOX_API_TOKEN` (else
  `NETBOX_API_TOKEN_READ`) — the spelling `netbox_probe.py` and the bench
  scripts already read; **the write token** is `NETBOX_API_TOKEN_WRITE`. Neither
  is ever written with a value in a file.

| Variable | Read by |
|---|---|
| `NETBOX_URL` (compose: from `APK_NETBOX_URL`; blank = `config.ini base_url`) | every binary, when `--netbox` is not given |
| `NETBOX_API_TOKEN` / `NETBOX_API_TOKEN_READ` | `netbox-agent`, `netbox-cli` |
| `NETBOX_API_TOKEN_WRITE` | `netbox-sync` |
| `APK_PLUGIN_BRIDGE_MQTT_HOST` (default `broker`), `APK_BAREMETAL_MQTT_PORT` | compose → the runner / `netbox-sync --broker` |
| `MQTT_HOST` / `MQTT_PORT` | the runner; also the default for `netbox-sync` and `netbox-agent --once` when `--broker`/`--broker-port` are not given (`apk_plugin_runner::broker_address()`) |

## Build, run, test

```sh
cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-netbox
COMPOSE_PROFILES=vendors docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.NETBOX/Docker/docker-compose.yml' up -d
# the write-back, once — try --dry-run first
COMPOSE_PROFILES=netbox-sync docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.NETBOX/Docker/docker-compose.yml' run --rm netbox-sync
```

The self test (`src/self_test.rs`, module `netbox`) checks, without a socket:
the self-test topics build, `config.ini` names the module, every leaf addresses
a legal topic, `state` needs no credential, an API path gets its trailing slash,
a slug is never empty, and an overlong id is refused rather than truncated. Last
checked 2026-10-30: `cargo test -p apkaudio-netbox` — 70 passed (incl. a golden
test per translated collection and the settings/version-range tests).

The dated 2026-09-07 connection audit lives in
`Documentation/🔍Audits/2026-09-07-every-way-this-repository-connects-to-netbox.md`
(paths rewritten to the current tree).

## Philosophy

What this code actually does, and where it does it.

* **The credential is the guarantee.** Reading and writing are separate
  binaries holding separate keys, and the read key cannot POST — `src/lib.rs`,
  `src/api.rs` (`TOKEN_ENV`, `WRITE_TOKEN_ENV`), `src/agent.rs`, `src/sync_main.rs`.
* **One client, one `Authorization` header.** All three binaries reach NetBox
  through `api::Client` — `src/api.rs`.
* **Report the honest partial.** With no token, `state` still says
  `reachable: true, credentialled: false`; a zero count is a complete read —
  `src/agent.rs`, `src/publish.rs`, `src/dcim.rs`.
* **The inventory of record is retained.** It does not change while the agent
  is down, so the last thing NetBox said stays on the bus — `src/publish.rs`.
  A row for a NetBox no agent polls any more (its `state` older than 300 s) is
  cleared by the running agent, so a moved address leaves no dead row behind.
* **Poll at the speed things change.** Sixty seconds against a Django app a
  person may be using — `src/agent.rs`.
* **Read the bus, not the hunters.** `netbox-sync` joins presence and identity
  from the bus, so a hunter written next year needs no change here —
  `src/sync_main.rs`, `src/discovered.rs`.
* **A quiet network is not an empty rack.** The sync never deletes or retires —
  `src/sync.rs`.
* **Refuse rather than truncate.** An overlong id is refused — `src/sync.rs`,
  checked in `src/self_test.rs`.

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*

<!-- wiki:smoke -->
**Smoke test** — ✅ PASS 3/3 since 2026-11-12 00:15 EST — [results](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/SMOKE.md)
<!-- /wiki:smoke -->
