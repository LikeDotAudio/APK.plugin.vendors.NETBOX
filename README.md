# APK:plugin:NETBOX

NetBox — the DCIM agent, plus the opt-in bus-to-NetBox sync.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `APK:plugins:Build` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.vendors.NETBOX.git) — crate `SRC/apkaudio-netbox`, bins `netbox-agent`, `netbox-sync`; built by the shared plugin image |
| **Profile** | `vendors` |
| **Talks to** | the broker only |

Real binaries nothing ran. Bridge networking: unicast HTTP only. The token comes from the environment, not a default in code. Moved into its own container by PLAN-3316.01.

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*
