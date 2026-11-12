// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Whether NetBox answered: the agent's record, and the container healthcheck
//! that reads it (`netbox-cli health`, LOOSE-plugin-netbox-pluginnetbox-reads-up).
//!
//! WHY NOT THE BASE CHECK. `apk-plugin-health` passes when the runner's tick
//! is being scheduled, and no more. Plugin-NETBOX read `Up (healthy)` through
//! 41 h of DNS failures while Netbox-App was down: the process was fine, the
//! thing it exists to read was gone. Unreachable is dead.
//!
//! THE RECORD. After every poll `netbox-agent` writes one line to
//! [`answer_file`] (on the /tmp tmpfs):
//!
//! ```text
//! answered <unix_s> <stale_after_s>
//! unanswered <unix_s> <stale_after_s> <why>
//! ```
//!
//! `stale_after_s` is the agent's own (3 × its poll interval), so the check
//! need not know `--interval`. A record older than that is a hung agent and
//! fails too. NetBox answering `/login/` is what passes: a missing or refused
//! token is a configuration the bus `state` already reports, not an outage.

/// Where the agent records, and the check reads. `APK_NETBOX_ANSWER_FILE` moves it.
pub fn answer_file() -> String {
    std::env::var("APK_NETBOX_ANSWER_FILE").unwrap_or_else(|_| "/tmp/apk-netbox.answer".to_string())
}

/// The line for one poll's outcome. `why` is flattened to one line.
pub fn record_line(now_s: u64, stale_after_s: u64, outcome: Result<(), &str>) -> String {
    match outcome {
        Ok(()) => format!("answered {now_s} {stale_after_s}"),
        Err(why) => format!("unanswered {now_s} {stale_after_s} {}", why.replace(['\n', '\r'], " ")),
    }
}

/// Write the record; a failure to write is said, never fatal.
pub fn record(now_s: u64, stale_after_s: u64, outcome: Result<(), &str>) {
    let path = answer_file();
    if let Err(e) = std::fs::write(&path, record_line(now_s, stale_after_s, outcome)) {
        apk_plugin_runner::elog!(warn, "⚠️  [NETBOX] cannot write {path}: {e}");
    }
}

/// The verdict on a record: `Ok(what)` is healthy, `Err(why)` is not.
pub fn judge(contents: Option<&str>, now_s: u64) -> Result<String, String> {
    let text = contents.map(str::trim).filter(|t| !t.is_empty()).ok_or("no poll recorded yet")?;
    let mut parts = text.splitn(4, ' ');
    let word = parts.next().unwrap_or_default();
    let at: u64 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| format!("unreadable record: {text}"))?;
    let stale_after: u64 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| format!("unreadable record: {text}"))?;
    let age = now_s.saturating_sub(at);
    if age > stale_after {
        return Err(format!("last poll {age}s ago (limit {stale_after}s) — the agent is not polling"));
    }
    match word {
        "answered" => Ok(format!("NetBox answered {age}s ago")),
        "unanswered" => Err(format!("NetBox did not answer {age}s ago: {}", parts.next().unwrap_or("no reason given"))),
        _ => Err(format!("unreadable record: {text}")),
    }
}

/// Lines said on the previous poll are not said again: a steady state is one
/// log line, and a change (including a recovery) is a new one.
#[derive(Default)]
pub struct Said {
    previous: std::collections::HashSet<String>,
    current: std::collections::HashSet<String>,
}

impl Said {
    /// `true` when `line` was not said on the previous poll (so print it).
    pub fn fresh(&mut self, line: &str) -> bool {
        self.current.insert(line.to_string());
        !self.previous.contains(line)
    }

    pub fn say(&mut self, line: String) {
        if self.fresh(&line) {
            apk_plugin_runner::elog!("{line}");
        }
    }

    /// Close a poll: what it said becomes what the next is compared against.
    pub fn end_poll(&mut self) {
        self.previous = std::mem::take(&mut self.current);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_within_its_window_is_healthy() {
        let line = record_line(1000, 180, Ok(()));
        assert!(judge(Some(&line), 1100).is_ok());
    }

    #[test]
    fn an_unanswered_poll_is_unhealthy_with_its_reason() {
        let line = record_line(1000, 180, Err("dns error: failed to lookup\naddress Netbox-App"));
        let why = judge(Some(&line), 1001).unwrap_err();
        assert!(why.contains("did not answer") && why.contains("Netbox-App"), "{why}");
    }

    #[test]
    fn a_stale_record_is_a_hung_agent() {
        let line = record_line(1000, 180, Ok(()));
        assert!(judge(Some(&line), 1181).unwrap_err().contains("not polling"));
    }

    #[test]
    fn nothing_recorded_is_unhealthy() {
        assert!(judge(None, 5).is_err());
        assert!(judge(Some("garbage"), 5).is_err());
    }

    #[test]
    fn a_steady_line_is_said_once_and_a_change_again() {
        let mut said = Said::default();
        assert!(said.fresh("up, but no token"));
        said.end_poll();
        assert!(!said.fresh("up, but no token"));
        said.end_poll();
        assert!(said.fresh("down"));
        said.end_poll();
        assert!(said.fresh("up, but no token"));
    }
}
