# PLUGIN.NETBOX operator manual

← [Manual and Artifacts](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

This manual is in ASD-STE100 Simplified Technical English.

## Purpose

This plugin reads your NetBox and puts the inventory on the bus. An optional second service writes discovered devices into NetBox. A command-line tool asks NetBox one question.

## Before you start

- A NetBox must run and answer. The default is `Netbox-App` on the compose network.
- The broker must run on the node.
- For reading, you must have a read token in `NETBOX_API_TOKEN`.
- For writing, you must have a write token in `NETBOX_API_TOKEN_WRITE`.
- Keep the tokens in the environment. Never put a token in a file in the repository.

## Start the reader

1. Set `NETBOX_API_TOKEN` in your shell.
2. Start the container:

```sh
COMPOSE_PROFILES=vendors docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.NETBOX/Docker/docker-compose.yml' up -d
```

3. Watch `APK.audio/System/Protocols/netbox/Device/#`.

With no token, the agent publishes only `state`. This is correct.

## Screen description

The plugin has no panel. The picture shows the closed set of collections that it reads, the token names and the main settings.

![Source listing of the NetBox collections and settings](../%F0%9F%93%B8Shots/collections.png)

## Operate

### Ask one question

1. Run `netbox-cli --netbox <URL> inventory`.
2. Read the JSON result. Other verbs are `alive`, `status`, `devices`, `sites`, `racks`, `ips` and `get <path>`.

### Write discovered devices into NetBox

CAUTION: This step changes the inventory of record. Run a dry run first.

1. Set `NETBOX_API_TOKEN_WRITE`.
2. Rehearse with `netbox-sync --dry-run`.
3. Start the `netbox-sync` profile to keep NetBox up to date.

The tool creates and updates. It never deletes.

### Write the site model into NetBox

1. Run `netbox-sync --from-model <URL of /api/bim/site.json>` with the write token.
2. Run it again to check. A second run writes nothing.

## Troubleshooting

| Problem | Cause | Action |
|---|---|---|
| `state` says `credentialled: false` | No token | Set `NETBOX_API_TOKEN` |
| NetBox answers 403 on a write | You use the read token | Use `NETBOX_API_TOKEN_WRITE` |
| Status says `partial` | NetBox version is outside 4.0.0 to 5.0.0 | Use a supported version |
| The container is unhealthy | NetBox did not answer, or no poll landed in 3 intervals | Start NetBox; read the log |
| `netbox-sync` exits with 0 and writes nothing | No write token and `--skip-without-token` | Set the write token |
| The `devices` leaf shows fewer rows than `count` | The leaf holds one page of 50 | Read `index` |

## Limits

- `index` holds at most 1000 devices.
- The sync skips `nmos_device` and `trunk_sim` by default.
- The reader never writes to NetBox.

*Part of APK.audio. MIT Licence.*
