# Principles PLUGIN.NETBOX keeps

Each rule is pointed at the code that keeps it; where the code bends one, it says so. Ecosystem
rules live in the root: [Doctrine](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.Doctrine.md),
[Refusal over fabrication](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.Refusal%20over%20fabrication.md),
[Data handoff](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/DATA%20HANDOFF%20PHILOSOPHY.md).

← [Philosophy](INDEX.md) · [Repo README](../../README.md)

| Principle | Kept by |
|---|---|
| **The credential is the guarantee.** Reading and writing are separate binaries with separate keys; the read key gets 403 on any POST, so the poller cannot write however its code changes. | `TOKEN_ENV` / `WRITE_TOKEN_ENV`, [`api.rs:103`, `:112`](../../SRC/apkaudio-netbox/src/api.rs); [`agent.rs`](../../SRC/apkaudio-netbox/src/agent.rs) header; `netbox-sync` refuses to start without the write key unless `--dry-run`, [`sync_main.rs`](../../SRC/apkaudio-netbox/src/sync_main.rs) `main`. |
| **One client, one `Authorization` header.** All three binaries reach NetBox through `api::Client`. | [`api.rs:168`](../../SRC/apkaudio-netbox/src/api.rs). |
| **Report the honest partial.** No token still publishes `state` (`reachable`, `credentialled: false`); a zero count is a complete read of an empty inventory; a NetBox that is down is published, not exited on. | `poll_once`, [`agent.rs:181`](../../SRC/apkaudio-netbox/src/agent.rs); [`dcim.rs`](../../SRC/apkaudio-netbox/src/dcim.rs) header. |
| **One topic grammar, tested without a bus.** `publish.rs` builds strings only; `parses_as_the_protocols_family` proves the leaves land in `System/Protocols/netbox/Device/{host}/…`. | `device_topic`, [`publish.rs:74`](../../SRC/apkaudio-netbox/src/publish.rs); `envelope`, `:111`. |
| **Poll at the speed things change.** 60 s against a Django app a person may be typing into. | `--interval` default, [`agent.rs`](../../SRC/apkaudio-netbox/src/agent.rs) `Cli`. |
| **Read the bus, not the hunters.** `netbox-sync` joins presence and identity from the retained bus, so a new hunter needs no change here. | `PRESENCE_WILDCARD` / `IDENTITY_WILDCARD`, [`discovered.rs:47-48`](../../SRC/apkaudio-netbox/src/discovered.rs). |
| **A quiet network is not an empty rack.** The sync never deletes or retires a device. | [`sync.rs`](../../SRC/apkaudio-netbox/src/sync.rs) header. |
| **The inventory of record holds hardware, not echoes.** Records that are another registry read back (`nmos_device`) or a simulator (`trunk_sim`) are never written; the list is configuration. | `sync_skip_protocols`, [`config.ini`](../../SRC/apkaudio-netbox/config.ini); `skipped`, [`sync_main.rs`](../../SRC/apkaudio-netbox/src/sync_main.rs). |
| **Identity is serial/MAC, never IP.** A device's NetBox `name` is its presence id; a make-less one is described by its serial, not a name that flips with ARP. | `device_body`, [`sync.rs`](../../SRC/apkaudio-netbox/src/sync.rs). |
| **A joiner gets the whole set, a display gets a page.** `devices` is a 50-row page; `index` is every device's identity, so absence can be proved. | `device_index`, [`dcim.rs`](../../SRC/apkaudio-netbox/src/dcim.rs). |
| **Keep up, write only what changed.** The daemon diffs each pass against the last and resyncs fully every 10 minutes. | `daemon_pass`, `FULL_RESYNC`, [`sync_main.rs`](../../SRC/apkaudio-netbox/src/sync_main.rs). |
| **Refuse rather than truncate.** A device id longer than NetBox's name column is refused. | `NAME_MAX`, [`sync.rs:88`, `:243`](../../SRC/apkaudio-netbox/src/sync.rs). |

## Where the code bends a rule

* **Unreachable is dead / trust decays.** The inventory leaves are *retained* (QoS 1,
  [`agent.rs:294-304`](../../SRC/apkaudio-netbox/src/agent.rs)) on purpose — the inventory of record does not change while the
  agent is down — so a reader must use each envelope's timestamp and the agent's
  `Agent/state` will, not the leaf's presence, to judge freshness. What is *not* kept is a row
  for a NetBox nobody polls: a foreign `Device/{host}/state` older than 300 s is swept by the
  agent ([`publish.rs` `orphan_leaves`](../../SRC/apkaudio-netbox/src/publish.rs)).
* The NetBox address has one home in this crate: [`settings.rs`](../../SRC/apkaudio-netbox/src/settings.rs)
  (argv → `$NETBOX_URL` → `config.ini base_url`, NetBox's own container port). The bench's host
  port is not restated here; DATABASE.server.NETBOX's compose `ports:` line owns it. (The
  2026-09-07 audit, now in [🔍Audits](../%F0%9F%94%8DAudits/2026-09-07-every-way-this-repository-connects-to-netbox.md), measured five copies.)
* **The bus speaks APK names.** NetBox field names never reach `…/netbox/Device/…`: one table per
  document in [`dcim.rs`](../../SRC/apkaudio-netbox/src/dcim.rs) (`TABLES`) renames them, pinned by a
  golden test per collection, so a NetBox schema change is a one-row edit.
* **Kept by design: the compose `extends: ../../../DISCOVERY.Engine/Docker/plugin-base.yml`.** Every
  plugin extends the engine's base service so the image, capability floor, broker variables and
  healthcheck are declared once (house plugin pattern; the SDK carries the same file for a
  standalone build). The shared volumes come the same way, by `include:` of `plugin-volumes.yml`.
