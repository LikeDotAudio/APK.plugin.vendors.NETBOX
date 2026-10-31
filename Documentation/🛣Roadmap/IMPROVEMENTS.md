# 🛣 Improvements — PLUGIN.NETBOX (from the 2026-10-30 architecture audit)

What this repo should change to meet the standard, most valuable first. Source: [🔍Audits/ARCHITECTURE-AUDIT.md](../%F0%9F%94%8DAudits/ARCHITECTURE-AUDIT.md).
← [Roadmap](INDEX.md)

| # | Improvement | Category | Effort (S/M/L) | Evidence |
|---|---|---|---|---|
| 1 | Repin `apkaudio-maclookup` from `rev = "7ba39dd…"` to `tag = "maclookup-v0.2.0"` — **Needs owner** (push LIB.MAC_LOOKUP, publish the tag; standalone builds need it for the shared cache and `Mac`; the workspace already resolves it via the engine `[patch]`). | Change management | S | `SRC/apkaudio-netbox/Cargo.toml` |

Everything else from the audit is delivered — see [🌍Publishing/DELIVERY.md](../%F0%9F%8C%8DPublishing/DELIVERY.md).
