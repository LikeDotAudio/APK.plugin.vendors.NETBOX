# PLUGIN.NETBOX delivery

← [Publishing](INDEX.md) · [Repo README](../../README.md)

## Built

No Dockerfile here. `netbox-agent`, `netbox-sync` and `netbox-cli` are compiled into the shared plugin
image `apk-plugins:local` from the `DISCOVERY.Engine/SRC` workspace:

```sh
docker build -f PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile --target plugins -t apk-plugins:local .
```

## Tested

By hand: `cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-netbox` (53 tests). At run
time the runner answers `outgoing/selftest_run` for module `netbox`. `netbox-sync --dry-run` is the
rehearsal before any write.

## Shipped

`Docker/docker-compose.yml` (two services extending `plugin-bridge` in
`DISCOVERY.Engine/Docker/plugin-base.yml`) is `include:`d into compose project `apk-audio`.
`Plugin-NETBOX` starts on nodes whose roles include `vendors`; `Plugin-NETBOX-Sync` only when
`netbox-sync` is named, and runs once. DockTor's `PODS/POD.manager/MANAGER.Docktor/K8/up-stack.sh`
rebuilds one stack. Output lands on the broker and in NetBox; there is no live URL of its own.

## Not automated

* No CI builds or tests it.
* Tokens (`NETBOX_API_TOKEN`, `NETBOX_API_TOKEN_WRITE`) are set by hand in the environment.
* `netbox-sync` is never scheduled: someone runs it.
* No registry: the image is built on each node.
