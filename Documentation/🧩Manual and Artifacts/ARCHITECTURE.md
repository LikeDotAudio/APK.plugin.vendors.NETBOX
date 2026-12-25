# PLUGIN.NETBOX architecture

One library crate, `apkaudio-netbox` (`SRC/apkaudio-netbox`, a member of the `DISCOVERY.Engine/SRC`
workspace), three binaries: a read-only poller on the bus, a write-back drain, and a CLI.

← [Manual and Artifacts](INDEX.md) · [Repo README](../../README.md)

## Use

```sh
cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-netbox      # 72 tests
COMPOSE_PROFILES=vendors docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.NETBOX/Docker/docker-compose.yml up -d
COMPOSE_PROFILES=netbox-sync docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.NETBOX/Docker/docker-compose.yml \
  run --rm netbox-sync --dry-run          # rehearse once; the service itself runs --daemon
# Tokens: NETBOX_API_TOKEN (read) / NETBOX_API_TOKEN_WRITE live in ~/.apk.secrets.env, never the repo;
# ~/.bashrc exports exactly those two, so `up-stack.sh DISCOVERY.Engine` from a shell passes them on.
netbox-cli --netbox http://Netbox-App:8080 inventory
```

## Modules (`src/`)

| File | Role |
|---|---|
| `api.rs` | the one HTTP client (`ureq`), token lookup, trailing-slash paths |
| `dcim.rs` | what each NetBox collection means; counts; device pages |
| `publish.rs` | topic grammar and the `envelope` — strings only, no broker |
| `discovered.rs` | joins `Discovery/+/+` presence with `System/Protocols/+/Device/#` identity into `Discovered` records |
| `sync.rs` | `Writer`: maps a discovered device to NetBox site/manufacturer/type/role/device; the only code that POSTs |
| `self_test.rs` | module `netbox` self test, answered by the runner |
| `agent.rs` | bin `netbox-agent` |
| `sync_main.rs` | bin `netbox-sync` |
| `main.rs` | bin `netbox-cli` |

## netbox-agent

`main` → `apk_plugin_runner::serve` (token `netbox`, compiled-in `config.ini`) → `run` on its own
thread with the runner's broker (`MQTT_HOST`/`MQTT_PORT`). `run` sets an `Agent/state` last will of
`unavailable`, then every `--interval` (60 s) `poll_once` publishes, retained, under
`APK.audio/System/Protocols/netbox/Device/{host}/`:

* `state` — always (no token needed): `reachable`, `credentialled`;
* `status`, `inventory`, `devices` (a 50-row page of full rows, for displays), `index` (EVERY device as
  `[id, name]` via NetBox's `fields=id,name`, ~50 bytes each, up to 1000 — what a joiner such as the NMOS
  bridge reads; `returned < count` says when it is not whole) — with a read token.

The session's MQTT packet ceiling is 1 MiB (`MAX_PACKET`): rumqttc's ~10 KB default refuses a larger
publish in the event loop AFTER `publish()` has returned ok, so a 138-device `devices` leaf (~38 KB) was
reported published and never reached the broker (2026-11-05).

Each tick also re-subscribes to `Device/+/state`, which replays the retained rows. Another
host's row whose `atMs` is older than `publish::STALE_AFTER_MS` (300 s — the bench's trust
window) is an orphan nobody polls any more — a NetBox the agent used to point at — and all five
of its leaves are cleared (`publish::orphan_leaves`). A second agent polling a second NetBox
restates its row every minute, so it is never swept.

Every pass calls `apk_plugin_runner::tick()`, and so does every 30 s slice of the wait between
passes, so the runner's per-agent stall clock is armed: a poll that hangs longer than
`APK_PLUGIN_STALL_SECS` (120 s) exits 75 and compose restarts it, while a long `--interval` does not.

`--once` skips the runner, polls once against `--broker`/`--broker-port` (default
`MQTT_HOST`/`MQTT_PORT`, via `apk_plugin_runner::broker_address()`), and exits.

## netbox-sync

Checks for `NETBOX_API_TOKEN_WRITE` first (unless `--dry-run`): without it, exit 1 — or, with
`--skip-without-token` (compose passes it, because DockTor starts the role on every bench), a note and
exit 0 with nothing written. Then it subscribes to the presence and identity wildcards on
`--broker`/`--broker-port` (default `MQTT_HOST`/`MQTT_PORT`; 1 MiB packets — the identity tree carries the
agent's own `devices` leaf), drains the retained burst until `--settle` s pass with no new retained message
(or `--deadline`), harvests `Discovered` records (optionally one `--protocol`), drops the protocols in
`config.ini sync_skip_protocols` (`nmos_device` — the NMOS registry read back, the bridge's own
registrations among them — and `trunk_sim`, the frame simulator; `--skip-protocol` replaces the list), and
runs each through `sync::Writer`. Never deletes.

One-shot (no `--daemon`): prints the JSON summary and exits. `--daemon` (`-c`, the compose service): after
the first pass it keeps watching and, every `--interval` s with something new on the bus, writes only the
devices whose discovered record changed since the last pass; every 10 minutes a full resync retries
refusals and puts back NetBox edits the bus disagrees with. Each pass logs one tally line (identified ·
same as last pass · created · updated · unchanged · refused) and names every refusal. It renews its
subscriptions on every reconnect.

A device with no make or model is described by its serial (MAC) before its hunter-given name: the NIC
hunter names a neighbour by IP or by MAC depending on ARP, and a name-first label flipped every run.

## Containers

| Container | Command | Profile | Network |
|---|---|---|---|
| `Plugin-NETBOX` | `netbox-agent` (address from `NETBOX_URL` ← `APK_NETBOX_URL`, else `config.ini base_url`) | `vendors` | `apk-audio_default` (bridge), via `plugin-bridge`; healthcheck `netbox-cli health` — healthy only while NetBox answers |
| `Plugin-NETBOX-Sync` | `netbox-sync --daemon --skip-without-token --broker …` (address as above), `restart: on-failure` (no token → exit 0, no loop) | `netbox-sync` | same; healthcheck disabled |

NetBox itself is `Netbox-App` from `PODS/POD.database/DATABASE.server.NETBOX`.

**Health is NetBox answering** ([`health.rs`](../../SRC/apkaudio-netbox/src/health.rs)). After every poll
`netbox-agent` writes `answered|unanswered <unix_s> <stale_after_s> [why]` to `/tmp/apk-netbox.answer`
(`APK_NETBOX_ANSWER_FILE`); `netbox-cli health` exits 1 when the last poll found NetBox not answering
`/login/`, or when no poll landed within 3 intervals. A missing or refused token stays healthy — `state`
on the bus says it. A steady log line is printed once, not every poll.

## The site model as a source

`src/model.rs` (with `netbox-sync --from-model <url>`) writes the BIM site model (`GET /api/bim/site.json`) into NetBox: devices, interfaces, cables, VLANs, prefixes, each get-or-create, found by IfcGlobalId.
