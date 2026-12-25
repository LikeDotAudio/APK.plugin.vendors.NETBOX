# PLUGIN.NETBOX contracts

← [Standards and Protocols](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

Every contract that this code keeps. Paths are under `SRC/apkaudio-netbox/`.

## MQTT topics

`APK.audio/System/Protocols/netbox/Device/{host}/{leaf}`, retained. `{host}` is the base URL after `sanitize_segment` (`src/publish.rs:47`).

| Leaf | Needs a token | Content |
|---|---|---|
| `state` | no | `reachable`, `credentialled` |
| `status` | yes | version, plugins, workers, `supported` |
| `inventory` | yes | count for each collection |
| `devices` | yes | one page of device rows (`--limit`, default 50) |
| `index` | yes | every device as `[id, name]`, up to 1000 |

Envelope (`src/publish.rs:156`): `{host, leaf, at, atMs, source: "apkaudio-netbox", transport: "http-rest", data}`. A row of another host older than 300 000 ms is cleared (`src/publish.rs:114`).

`netbox-agent` also sets `…/netbox/Agent/state` with a last will `unavailable`.

## Subscribed by `netbox-sync`

| Topic | Kept by |
|---|---|
| `APK.audio/Discovery/+/+` | `src/discovered.rs:47` |
| `APK.audio/System/Protocols/+/Device/#` | `src/discovered.rs:48` |

The link between the two is the `presence_topic` leaf (`src/discovered.rs:43`).

## NetBox REST API

Header `Authorization: Token <key>` for both token formats. A refusal is HTTP 403. Collections read (`src/dcim.rs:50`): `dcim/sites`, `dcim/racks`, `dcim/manufacturers`, `dcim/device-types`, `dcim/devices`, `dcim/interfaces`, `dcim/cables`, `ipam/ip-addresses`. Only `Client::send` writes (`src/api.rs`).

## Site model input

`netbox-sync --from-model <url>` reads schema `apk.bim.site-json/1` (`src/model.rs:50`), the JSON form of the IFC4X3 site model. It writes devices, interfaces, cables, VLANs and prefixes, keyed by the IfcGlobalId (asset tag). Protocol name `ifc-model` (`:48`).

## Environment variables

| Name | Use | Kept by |
|---|---|---|
| `NETBOX_API_TOKEN`, `NETBOX_API_TOKEN_READ` | read | `src/api.rs:84` |
| `NETBOX_API_TOKEN_WRITE` | write | `src/api.rs:93` |
| `NETBOX_URL` (compose passes `APK_NETBOX_URL`) | which NetBox | `src/settings.rs` |
| `APK_NETBOX_ANSWER_FILE` | health record, default `/tmp/apk-netbox.answer` | `src/health.rs:26` |

## Command line

```
netbox-agent [--netbox URL] [--interval 60] [--limit 50] [--once] [--broker H --broker-port N]
netbox-sync [--netbox URL] [--broker H] [--broker-port N] [--site "APK Bench"] [--settle 3] [--deadline 60] [--dry-run] [--protocol P] [--skip-protocol P,...] [--skip-without-token] [--daemon] [--interval 10] [--from-model URL]
netbox-cli [--netbox URL] [--limit 50] alive|status|inventory|devices|sites|racks|ips|get <path>
netbox-cli health
```

## Configuration keys (`config.ini`, `[netbox]`)

`raise`, `enabled`, `base_url`, `supported_min` 4.0.0, `supported_below` 5.0.0, `topic_publish`, `sync_skip_protocols`.

## Shared runner contracts

The binary is built on `apk-plugin-runner` (the `APK.plugin.SDK` repository). The runner keeps these contracts for this module. File paths are those of the monorepo engine tree.

| Contract | Value | Kept by |
|---|---|---|
| Broker | `MQTT_HOST`, `MQTT_PORT`, `APK_MQTT_USERNAME`, `APK_MQTT_PASSWORD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:363` (usage text), `Docker/plugin-base.yml` |
| Config, retained | `APK.audio/System/Protocols/netbox/config` (the compiled-in `config.ini` as JSON), `/status` = `online`, `/host` on a broker the bench owns | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:181` |
| Last will, retained | `APK.audio/System/Protocols/netbox/incoming/state` = `unavailable` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:36` |
| Tick | `APK.audio/System/Protocols/netbox/incoming/telemetry`: `uptime_s`, `pid`, `last_tick_age_s`, `image_rev`, `counters` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:409` |
| API description | `APK.audio/System/Protocols/netbox/incoming/api` (retained); asked again on `APK.audio/System/Protocols/netbox/outgoing/api_get` | `DISCOVERY.Engine/SRC/RUNNER/src/api.rs:262`, `wire.rs:152` |
| Self test | `APK.audio/System/Protocols/netbox/outgoing/selftest` and `/outgoing/selftest_run`; the result comes back in the `incoming/` family | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:159`, `wire.rs:337` |
| Override | `APK_PLUGIN_CONFIG` = a `config.ini` file that replaces the compiled-in one | `DISCOVERY.Engine/SRC/RUNNER/src/group.rs:34` |
| Watchdog | `APK_PLUGIN_STALL_SECS` (default 120), `APK_PLUGIN_DRAIN_SECS` (default 8), `APK_POD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:369` |
| Command line | no arguments runs; `--help`, `--version` print and exit; anything else exits 2 | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:355` |
| Disable | `enabled = false` in the module section: the process idles and reports `stub`, "disabled in config" | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:446` |
| Health check | `apk-plugin-health` reads the file the tick writes | `DISCOVERY.Engine/Docker/plugin-base.yml` |
| Loopback telemetry | `GET /status` and `GET /telemetry` on `127.0.0.1:8203`; `APK_TELEMETRY_PORT` moves it, `0` turns it off | `SRC` `agent.toml` `[telemetry]`, `DISCOVERY.Engine/SRC/RUNNER/src/loopback.rs:53` |

## Identity leaves that `netbox-sync` reads

The first leaf that is present wins (`src/discovered.rs:52`).

| Field | Leaves |
|---|---|
| make | `make`, `manufacturer`, `vendor` |
| model | `model` |
| class | `deviceClass`, `device_class`, `device_type`, `host_type` |
| name | `name`, `device`, `service` |
| serial | `serial` |
| address | `address`, `addresses`, `resource`, `hostname`, `host` |
| firmware, notes | `firmware`, `notes` |

The presence documents can also hold `presence_topic` (`src/discovered.rs:186`).

## Objects that `netbox-sync` writes

It gets or creates the site, manufacturer, device role, device type and device (`src/sync.rs:286`, `:339`).

| Device field | Value |
|---|---|
| `name` | the presence device id |
| `asset_tag` | the device id, or the IfcGlobalId for a site-model device; not set when too long |
| `serial` | as heard |
| `description` | `<make model, or serial, or name> — discovered over <protocol>` |
| `comments` | lines `deviceId:`, `address:`, `firmware:`, `notes:`, `identity:` and the line `written by apkaudio-netbox …` |

From a site model it also writes interfaces, cables, VLANs and prefixes, with `description` = `ifc:<IfcGlobalId>` (`src/model.rs:215`).

## Health record

`netbox-agent` writes one line to the answer file: `answered <unix s> <stale after s>` or `unanswered <unix s> <stale after s> <reason>` (`src/health.rs:30`). `netbox-cli health` is healthy only for a fresh `answered` line (`src/health.rs:46`).

## Containers

`Plugin-NETBOX` (profile `vendors`) runs `netbox-agent`. `Plugin-NETBOX-Sync` (profile `netbox-sync`) runs `netbox-sync --daemon --skip-without-token` (`Docker/docker-compose.yml`).

## Log lines and problem records (shared runner)

| Topic | Direction | Retained | Content | Kept by (engine tree) |
|---|---|---|---|---|
| `APK.audio/System/Log/netbox/{level}` | publish | no | contract `LogLine`: every line the runner or `elog!` prints | `DISCOVERY.Engine/SRC/RUNNER/src/report.rs:5`, `:273` |
| `APK.audio/System/Problems/netbox/{key}` | publish, clear | yes | contract `ProblemRecord`: raised while a fault lasts | `DISCOVERY.Engine/SRC/RUNNER/src/report.rs:177`, `:185` |

`netbox-sync` uses the same report contract with the token `netbox-sync` (`src/sync_main.rs:377`).

## Names in the source that are not contracts

The source holds these names. Each one is not a contract, for the reason given.

| Name | File and line | Why |
|---|---|---|
| `APK.audio/Discovery/visa/visa` | `SRC/apkaudio-netbox/src/discovered.rs:297` | test value in unit test code: instance of pattern `APK.audio/Discovery/{protocol}/{deviceId}`; full value `APK.audio/Discovery/visa/visa:3145J01840` |
| `APK.audio/System/Protocols/dante/Device/Metro16-DANTE2AVB` | `SRC/apkaudio-netbox/src/discovered.rs:306` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/<protocol>/Device/<device path>` |
| `APK.audio/Discovery/dante/dante` | `SRC/apkaudio-netbox/src/discovered.rs:307` | test value in unit test code: instance of pattern `APK.audio/Discovery/{protocol}/{deviceId}`; full value `APK.audio/Discovery/dante/dante:00:0a:92:02:77:5b` |
| `APK.audio/System/Protocols/visa/Device/Spectrum/N9340B/DevCN03480580` | `SRC/apkaudio-netbox/src/discovered.rs:329` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/<protocol>/Device/<device path>` |
| `APK.audio/Discovery/ptp/ptp` | `SRC/apkaudio-netbox/src/discovered.rs:347` | test value in unit test code: instance of pattern `APK.audio/Discovery/{protocol}/{deviceId}`; full value `APK.audio/Discovery/ptp/ptp:00_07_F5_FF_FE_42_06_A2-1-d44` |
| `APK.audio/Discovery/dnssd/dnssd` | `SRC/apkaudio-netbox/src/discovered.rs:361` | test value in unit test code: instance of pattern `APK.audio/Discovery/{protocol}/{deviceId}`; full value `APK.audio/Discovery/dnssd/dnssd:44:FA:66:E4:2F:BF` |
| `APK.audio/System/Protocols/visa/Device/Power/66104A/Dev730-4/Reading/Read_IDN` | `SRC/apkaudio-netbox/src/discovered.rs:378` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/visa/Device/…/Reading/<command>` |
| `APK.audio/System/Protocols/midi/Device/Input/Dev0` | `SRC/apkaudio-netbox/src/discovered.rs:384` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/<protocol>/Device/<device path>` |
| `APK.audio/Discovery/midi/midi` | `SRC/apkaudio-netbox/src/discovered.rs:385` | test value in unit test code: instance of pattern `APK.audio/Discovery/{protocol}/{deviceId}`; full value `APK.audio/Discovery/midi/midi:Midi-Through` |
| `APK.audio/System/Protocols/visa/Device/DMM/34401A/DevUS36012345` | `SRC/apkaudio-netbox/src/sync/tests.rs:30` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/<protocol>/Device/<device path>` |

## Additions from the line-by-line audit

Paths follow the convention at the top of this page.

### Agent, CLI and data shapes

| Contract | Detail | Kept at |
|---|---|---|
| Agent | maximum packet 1 MiB; subscribes `…/netbox/Device/+/state`, QoS 0, to clear rows of other hosts | `src/agent.rs:192`, `:234`, `src/publish.rs:117` |
| HTTP | request 10 s, connect 3 s; alive is `GET /login/` 200; API path `/api/{path}/` | `src/api.rs:53`, `:67`, `:196`, `:362` |
| `netbox-cli` exit codes | `health` 0 or 1; refused 2, unreachable 1, failed 2 | `src/main.rs:149-152` |
| `status` data | `netboxVersion`, `fullVersion`, `djangoVersion`, `pythonVersion`, `hostname`, `rqWorkersRunning`, `plugins`, `supported`, `supportedRange` | `src/dcim.rs:93-150` |
| `inventory`, `devices`, `index` data | `{objects, counts, unreadable}`; `{count, returned, devices[id, name, status, site, rack, position, role, deviceType, manufacturer, serial, primaryIp]}`; `{count, returned, index}`, limit 1000 | `src/dcim.rs:245-268` |
| Field limits | name 64, asset tag 50, serial 50; default role `Discovered`, default model `Unknown` | `src/sync.rs:88-92` |
| Sync daemon | full resync 600 s; `-c` and `--continuous` are aliases of `--daemon`; one JSON summary line | `src/sync_main.rs:132`, `:244-255`, `:319` |

## Audit coverage

**Read line by line** (18 files): `.gitignore`, `Docker/docker-compose.yml`, `SRC/apkaudio-netbox/Cargo.toml`, `SRC/apkaudio-netbox/agent.toml`, `SRC/apkaudio-netbox/config.ini`, `SRC/apkaudio-netbox/src/agent.rs`, `SRC/apkaudio-netbox/src/api.rs`, `SRC/apkaudio-netbox/src/dcim.rs`, `SRC/apkaudio-netbox/src/discovered.rs`, `SRC/apkaudio-netbox/src/health.rs`, `SRC/apkaudio-netbox/src/lib.rs`, `SRC/apkaudio-netbox/src/main.rs`, `SRC/apkaudio-netbox/src/model.rs`, `SRC/apkaudio-netbox/src/publish.rs`, `SRC/apkaudio-netbox/src/self_test.rs`, `SRC/apkaudio-netbox/src/settings.rs`, `SRC/apkaudio-netbox/src/sync.rs`, `SRC/apkaudio-netbox/src/sync_main.rs`.

Limit of that reading: blank lines, comment-only `//` lines, lines that hold only a closing bracket, and inline `#[cfg(test)]` modules were left out. A line was cut at 300 characters.

**Read in part** (the first lines, as a sample): `SRC/apkaudio-netbox/tests/fixtures/site-model.json`.

**Not read:** `.github/workflows/ci.yml`, `SRC/apkaudio-netbox/src/sync/tests.rs`.

*Part of APK.audio. MIT Licence.*
