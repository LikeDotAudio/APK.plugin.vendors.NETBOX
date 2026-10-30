# Smoke test — PLUGIN.NETBOX

Is `PLUGIN.NETBOX` deployed? Written by `.apk.scripts/smoke.py` from the module's own shape; what each check means is in that script's header.

← [Wiki home](../README.md)

**✅ PASS** — 3/3 checks, since 2026-10-30 14:35 EDT

| Check | Target | Result | Detail |
|---|---|---|---|
| pushed | [APK.plugin.vendors.NETBOX](https://github.com/LikeDotAudio/APK.plugin.vendors.NETBOX.git) | ✅ | HEAD is on origin |
| container | `Plugin-NETBOX` | ✅ | running, healthy |
| container | `Plugin-NETBOX-Sync` | ✅ | one-shot, exited 0 |

Re-run: `python3 .apk.scripts/smoke.py PODS/POD.THICK/PLUGINS/PLUGIN.NETBOX`

<!-- smoke:sig d1b3156046e4 since 2026-10-30 14:35 EDT -->
