# The character of PLUGIN.NETBOX

← [Philosophy](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

## What it cares about

It cares that the inventory of record changes only on purpose. It cares that a healthy stack does not look dead, and a dead source does not look healthy.

## Its voice

"IT READS AND IT DOES NOT WRITE, and that is enforced by the credential rather than by this file's good intentions." (`src/agent.rs`).

"A ZERO COUNT IS A COMPLETE READ." (`src/agent.rs`).

"a wrong `PATCH` is not a bad reading, it is a rack that no longer matches the room" (`src/api.rs`).

## Odd choices, and the scars behind them

- **Two keys.** NetBox itself refuses a POST from the read key. The team measured this; they did not assume it (`src/api.rs:39`).
- **Unreachable is dead.** The container read `Up (healthy)` through 41 hours of DNS failures while NetBox was down. The health check now asks whether NetBox answered (`src/health.rs`).
- **A 1 MiB packet.** The default of the MQTT library refused a 38 KB `devices` leaf after `publish()` said ok. The leaf never reached the broker (2026-11-05, `src/agent.rs:134`).
- **Echoes are not inventory.** 11 722 of 11 844 devices in one NetBox were echoes of the NMOS registry. `nmos_device` is skipped (ROAD-3471, `config.ini`).
- **A long ID is refused, not cut.** A truncated `deviceId` could join two devices (`src/sync.rs:42`).
- **Name by serial first.** A hunter named a neighbour by IP or by MAC, and a name-first label changed on every run (`src/sync.rs:374`).

*Part of APK.audio. MIT Licence.*
