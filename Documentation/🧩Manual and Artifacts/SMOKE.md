# Smoke test — PLUGIN.NETBOX

Is `PLUGIN.NETBOX` deployed? Written by `.apk.scripts/smoke.py` from the module's own shape; what each check means is in that script's header.

← [Wiki home](../README.md)

**❌ FAIL** — 2/3 checks, since 2026-10-30 12:51 EDT

| Check | Target | Result | Detail |
|---|---|---|---|
| pushed | [APK.plugin.vendors.NETBOX](https://github.com/LikeDotAudio/APK.plugin.vendors.NETBOX.git) | ✅ | HEAD is on origin |
| container | `Plugin-NETBOX` | ✅ | running, healthy |
| container | `Plugin-NETBOX-Sync` | ❌ | one-shot, exited 1 |

Re-run: `python3 .apk.scripts/smoke.py PODS/POD.THICK/PLUGINS/PLUGIN.NETBOX`

<!-- smoke:sig 0d8ec5f78f59 since 2026-10-30 12:51 EDT -->
