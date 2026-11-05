// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! What this crate reads from its own `config.ini`, and from the environment.
//!
//! WHAT THIS OWNS. Two answers every binary needs and none should restate:
//! which NetBox to ask (`base_url`), and which NetBox versions this crate's
//! reading of the API was measured against (`supported_versions`). Both are
//! compiled in from `config.ini` ([`CONFIG_INI`]) so a binary built on a box
//! with no checkout still has them, and both are published retained by the
//! runner as the module's config, so a reader sees the same values the code
//! uses.
//!
//! WHERE THE NETBOX ADDRESS COMES FROM, IN ORDER (2026-10-30 audit, NETBOX #2):
//! `--netbox` on argv, else `$NETBOX_URL` (the same name WEB.OsApi reads), else
//! `[netbox] base_url` here. The default is the NetBox container's own port on
//! the compose network (`Netbox-App:8080`), which is NetBox's fact and not the
//! bench's: the HOST port is DATABASE.server.NETBOX's compose `ports:` line and
//! is restated nowhere in this crate. A shell run on the host exports
//! `NETBOX_URL=http://127.0.0.1:<port>` from that line.

use apk_plugin_runner::ini_to_json;
use serde_json::Value;

/// This crate's `config.ini`, compiled in. One copy for every binary.
pub const CONFIG_INI: &str = include_str!("../config.ini");

/// The section every key below lives in — the protocol token.
const SECTION: &str = "netbox";

/// The environment variable that overrides `[netbox] base_url`.
pub const BASE_ENV: &str = "NETBOX_URL";

/// One key of `[netbox]`, trimmed, or `None` when absent or blank.
pub fn key(ini: &str, name: &str) -> Option<String> {
    ini_to_json(ini)
        .get(SECTION)
        .and_then(|section| section.get(name))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// The NetBox base URL: `$NETBOX_URL`, else `[netbox] base_url`.
///
/// Argv is the caller's to check first (clap); this is what an absent
/// `--netbox` means. Empty when neither says — which `config_is_complete`
/// (the self test) and the tests below make impossible for the shipped file.
/// `[netbox] sync_skip_protocols`: protocols netbox-sync never writes.
pub fn sync_skip_protocols() -> Vec<String> {
    skip_list(key(CONFIG_INI, "sync_skip_protocols").as_deref().unwrap_or(""))
}

/// `"a, b,,c"` → `["a", "b", "c"]`.
pub fn skip_list(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|p| !p.is_empty()).map(str::to_string).collect()
}

pub fn base_url() -> String {
    resolve_base(std::env::var(BASE_ENV).ok(), CONFIG_INI)
}

/// `[netbox] base_url` as shipped, ignoring the environment — what the self
/// test builds its (never-sent) clients against.
pub fn shipped_base() -> String {
    key(CONFIG_INI, "base_url").unwrap_or_default()
}

/// [`base_url`] with its two inputs passed in, so it can be tested.
pub fn resolve_base(env: Option<String>, ini: &str) -> String {
    env.map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| key(ini, "base_url"))
        .unwrap_or_default()
}

/// A dotted version, compared numerically arc by arc (`4.10` > `4.9`).
fn arcs(version: &str) -> Option<Vec<u64>> {
    let core = version.trim().trim_start_matches('v');
    // `4.7.0-Docker-3.4.1` and `4.7.0+build` carry their own suffixes; only the
    // leading dotted number is NetBox's version.
    let core = core.split(|c: char| c != '.' && !c.is_ascii_digit()).next()?;
    let parsed: Option<Vec<u64>> = core.split('.').map(|arc| arc.parse().ok()).collect();
    parsed.filter(|v| !v.is_empty())
}

fn compare(a: &[u64], b: &[u64]) -> std::cmp::Ordering {
    let width = a.len().max(b.len());
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    (0..width)
        .map(|i| at(a, i).cmp(&at(b, i)))
        .find(|o| o.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}

/// The NetBox versions this crate's reading of the API is measured against:
/// `min <= version < below`, from `[netbox] supported_min` / `supported_below`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Supported {
    pub min: String,
    pub below: String,
}

impl Supported {
    /// From `config.ini`; `None` when either key is missing or unreadable.
    pub fn from_ini(ini: &str) -> Option<Self> {
        let min = key(ini, "supported_min")?;
        let below = key(ini, "supported_below")?;
        arcs(&min)?;
        arcs(&below)?;
        Some(Self { min, below })
    }

    /// The compiled-in range.
    pub fn configured() -> Option<Self> {
        Self::from_ini(CONFIG_INI)
    }

    /// `Some(true)` inside the range, `Some(false)` outside, `None` when the
    /// version NetBox reported cannot be read as a version at all.
    pub fn admits(&self, version: &str) -> Option<bool> {
        let v = arcs(version)?;
        let min = arcs(&self.min)?;
        let below = arcs(&self.below)?;
        Some(compare(&v, &min).is_ge() && compare(&v, &below).is_lt())
    }

    /// `>=4.0.0 <5.0.0` — how the range is said in a log line and on `Agent/state`.
    pub fn describe(&self) -> String {
        format!(">={} <{}", self.min, self.below)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The manifest the binary compiles in parses, declares the loopback port
    /// and lists every key of config.ini's [netbox] that code reads (ROAD-3472).
    #[test]
    fn the_compiled_in_manifest_parses_and_reads_every_config_key() {
        let manifest = apkaudio_contracts::embedded_manifest!().expect("agent.toml parses");
        assert_eq!(manifest.name, "netbox");
        assert_eq!(manifest.telemetry_port, 8203);
        let config = apk_plugin_runner::ini_to_json(include_str!("../config.ini"));
        let keys: Vec<&str> = config["netbox"].as_object().unwrap().keys().map(String::as_str).collect();
        // `enabled` is read by apk-plugin-runner (module_enabled), `topic_publish`
        // by the shell's bus-ledger.js — both listed in agent.toml [config].
        assert_eq!(sync_skip_protocols(), ["nmos_device", "trunk_sim"]);
        assert_eq!(manifest.unread_config_keys(keys), Some(0), "every [netbox] key is read — `enabled` by the runner (module_enabled)");
    }

    #[test]
    fn the_shipped_config_names_a_base_and_a_range() {
        assert_eq!(key(CONFIG_INI, "base_url").as_deref(), Some("http://Netbox-App:8080"));
        let range = Supported::configured().expect("config.ini declares supported_min/supported_below");
        // DATABASE.server.NETBOX/SRC/api_contract.json says `netbox_major: 4`.
        assert!(range.admits("4.7.0").unwrap());
        assert!(!range.admits("5.0.0").unwrap());
    }

    #[test]
    fn the_environment_wins_over_the_file_and_blank_does_not() {
        let ini = "[netbox]\nbase_url = http://from-file:8080\n";
        assert_eq!(resolve_base(Some("http://from-env:1".into()), ini), "http://from-env:1");
        assert_eq!(resolve_base(Some("   ".into()), ini), "http://from-file:8080");
        assert_eq!(resolve_base(None, ini), "http://from-file:8080");
        assert_eq!(resolve_base(None, "[netbox]\n"), "");
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        let range = Supported { min: "4.0".into(), below: "5.0".into() };
        assert_eq!(range.admits("4.10.2"), Some(true));
        assert_eq!(range.admits("v4.7.0-Docker-3.4.1"), Some(true));
        assert_eq!(range.admits("3.7.8"), Some(false));
        assert_eq!(range.admits("5.0.0"), Some(false));
        assert_eq!(range.admits("not a version"), None);
        assert_eq!(range.describe(), ">=4.0 <5.0");
    }

    #[test]
    fn a_range_with_a_missing_end_is_no_range() {
        assert_eq!(Supported::from_ini("[netbox]\nsupported_min = 4.0\n"), None);
        assert_eq!(Supported::from_ini("[netbox]\nsupported_min = x\nsupported_below = 5\n"), None);
    }
}
