// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! A discovered device, read from the TWO documents that now describe it.
//!
//! WHAT THIS OWNS. The join `netbox-sync` writes from. Since PLAN-3318.01 the
//! retained `APK.audio/Discovery/{protocol}/{deviceId}` is a device's STATUS
//! only — `lastOnline`, `lastOffline`, `lastDiscovered` — and carries no
//! `deviceId`, make, model or address. Identity lives on the hunter's own
//! retained `APK.audio/System/Protocols/{proto}/Device/…` topics, tied back by
//! the link the plugin runner writes at `{device prefix}/presence_topic`. A
//! sync that read the Discovery topic alone skipped every device on the bench
//! and wrote nothing. PLAN-3367.01. Must not: talk to NetBox, or name a device,
//! a make or a model in source — the join is the wire's own link.
//!
//! TWO SHAPES OF IDENTITY, BOTH MEASURED ON THIS BENCH 2026-09-27. Most hunters
//! write one scalar LEAF per field under the prefix (`…/dante/Device/Metro16-
//! DANTE2AVB/manufacturer PreSonus`). VISA writes ONE JSON DOCUMENT at the
//! prefix with `presence_topic` inside it. Both are read.
//!
//! KEYED ON THE PRESENCE TOPIC'S `{deviceId}`, WHICH IS WHAT THE PROTOCOL
//! DOCUMENT LINKS TO. It is the id the hunter chose for the device — serial or
//! MAC, never an address — and it is the `name` every row this crate wrote
//! before the move already carries. Several prefixes can link one id (dnssd
//! files one Apple TV under six service types); they are one box, one row, and
//! their fields are merged in prefix order.
//!
//! IDENTITY IS KNOWN, OR THE DEVICE IS NOT WRITTEN. A link with nothing beside
//! it says a device exists and nothing about what it is; filing it as
//! "Unknown / Discovered" is an inventory row nobody can use. Such links are
//! COUNTED — `unidentified` in the summary — and not warned about one by one.
//!
//! Twin: `PROTOCOL.discovery.NMOS/SRC/bridge/src/discovered.rs`, which is the
//! same join held live rather than drained. The field names below are the
//! wire's; which hunter writes which is recorded nowhere here.

use apkaudio_contracts::discovery_presence;
use serde_json::Value;
use std::collections::BTreeMap;

pub const DISCOVERY_ROOT: &str = "APK.audio/Discovery/";
pub const PROTOCOLS_ROOT: &str = "APK.audio/System/Protocols/";
/// Twin: `DISCOVERY.Engine/SRC/RUNNER/src/presence/mod.rs` `LINK_LEAF`.
pub const LINK_LEAF: &str = "presence_topic";

/// What the drain subscribes to: the presence documents, and the identity
/// subtree beside them. `Device/#` so an agent's own `config` is never read.
pub const PRESENCE_WILDCARD: &str = "APK.audio/Discovery/+/+";
pub const IDENTITY_WILDCARD: &str = "APK.audio/System/Protocols/+/Device/#";

/// Which wire leaves say which field, most specific first; the first present
/// wins.
const MAKE: [&str; 3] = ["make", "manufacturer", "vendor"];
const MODEL: [&str; 1] = ["model"];
const CLASS: [&str; 4] = ["deviceClass", "device_class", "device_type", "host_type"];
const NAME: [&str; 3] = ["name", "device", "service"];
const SERIAL: [&str; 1] = ["serial"];
const ADDRESS: [&str; 5] = ["address", "addresses", "resource", "hostname", "host"];
const FIRMWARE: [&str; 1] = ["firmware"];
const NOTES: [&str; 1] = ["notes"];

/// Every leaf worth holding. `Reading/…`, `Channel/…`, `rtt_ms` are state.
fn is_identity_leaf(leaf: &str) -> bool {
    [&MAKE[..], &MODEL, &CLASS, &NAME, &SERIAL, &ADDRESS, &FIRMWARE, &NOTES]
        .iter()
        .any(|set| set.contains(&leaf))
}

/// One device, as both documents say it. Empty string = not said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The presence topic's last segment — the NetBox `name`.
    pub device_id: String,
    /// The presence topic's protocol segment.
    pub protocol: String,
    pub make: String,
    pub model: String,
    pub class: String,
    pub name: String,
    pub serial: String,
    pub address: String,
    pub firmware: String,
    pub notes: String,
    /// `lastOnline` later than `lastOffline`. `None` = no presence document.
    pub online: Option<bool>,
    /// Every identity prefix that links here. Provenance.
    pub prefixes: Vec<String>,
    /// NetBox `asset_tag` when it is not the device id: a site-model device's
    /// IfcGlobalId (`model.rs`). Empty for a bus record.
    pub asset_tag: String,
}

impl Found {
    /// Something that says what the box IS. Serial and address locate a thing
    /// without describing it.
    pub fn is_identified(&self) -> bool {
        !(self.make.is_empty() && self.model.is_empty() && self.class.is_empty() && self.name.is_empty())
    }

    fn fill_from(&mut self, fields: &BTreeMap<String, String>) {
        let pick = |keys: &[&str]| {
            keys.iter().find_map(|k| fields.get(*k).filter(|v| !v.is_empty()).cloned()).unwrap_or_default()
        };
        for (mine, keys) in [
            (&mut self.make, &MAKE[..]),
            (&mut self.model, &MODEL),
            (&mut self.class, &CLASS),
            (&mut self.name, &NAME),
            (&mut self.serial, &SERIAL),
            (&mut self.address, &ADDRESS),
            (&mut self.firmware, &FIRMWARE),
            (&mut self.notes, &NOTES),
        ] {
            if mine.is_empty() {
                *mine = pick(keys);
            }
        }
    }
}

/// A leaf value as text: a JSON string unwrapped, anything else as written,
/// and the hunters' "I do not know" marks (`-`, `?`) read as not said.
fn scalar(raw: &str) -> String {
    let raw = raw.trim();
    let text = match serde_json::from_str::<Value>(raw) {
        Ok(Value::String(s)) => s,
        _ => raw.to_string(),
    };
    let text = text.trim();
    if matches!(text, "-" | "?" | "null") { String::new() } else { text.to_string() }
}

/// The join's state after a drain.
#[derive(Debug, Default)]
pub struct Discovered {
    /// prefix → presence topic.
    links: BTreeMap<String, String>,
    /// prefix → identity leaf → value.
    fields: BTreeMap<String, BTreeMap<String, String>>,
    /// presence topic → online.
    presence: BTreeMap<String, bool>,
}

/// What a drain ended with.
#[derive(Debug, Default)]
pub struct Harvest {
    /// Linked, identified, and with a presence document. Keyed by device id.
    pub devices: BTreeMap<String, Found>,
    /// Linked and with presence, but nothing says what it is.
    pub unidentified: usize,
    /// Presence documents no identity prefix links to.
    pub unlinked: usize,
}

impl Discovered {
    pub fn new() -> Self {
        Self::default()
    }

    /// Fold one retained message in. Anything this join does not read is
    /// ignored without a word — the subtree is mostly readings.
    pub fn ingest(&mut self, topic: &str, payload: &[u8]) {
        if topic.starts_with(DISCOVERY_ROOT) {
            if split_presence(topic).is_none() {
                return;
            }
            match discovery_presence::parse(payload) {
                Some(doc) => {
                    self.presence.insert(topic.to_string(), discovery_presence::is_online(&doc));
                }
                // A retraction, or a document that is not presence.
                None => {
                    self.presence.remove(topic);
                }
            }
            return;
        }
        if !device_path(topic) {
            return;
        }
        let text = String::from_utf8_lossy(payload);

        // SHAPE TWO: one JSON document at the prefix, the link inside it.
        if text.trim_start().starts_with('{')
            && let Ok(Value::Object(doc)) = serde_json::from_str::<Value>(&text)
        {
            let link = doc.get(LINK_LEAF).and_then(Value::as_str).map(scalar).unwrap_or_default();
            if !link.is_empty() || self.links.contains_key(topic) {
                let fields = doc
                    .iter()
                    .filter(|(k, _)| is_identity_leaf(k))
                    .map(|(k, v)| (k.clone(), scalar(&v.to_string())))
                    .filter(|(_, v)| !v.is_empty())
                    .collect();
                self.fields.insert(topic.to_string(), fields);
                self.set_link(topic, &link);
                return;
            }
        }

        if payload.is_empty() && self.links.contains_key(topic) {
            self.fields.remove(topic);
            self.set_link(topic, "");
        }
        let Some((prefix, leaf)) = topic.rsplit_once('/') else { return };
        if !device_path(prefix) {
            return;
        }
        let value = if payload.is_empty() { String::new() } else { scalar(&text) };
        if leaf == LINK_LEAF {
            self.set_link(prefix, &value);
        } else if is_identity_leaf(leaf) {
            let fields = self.fields.entry(prefix.to_string()).or_default();
            if value.is_empty() {
                fields.remove(leaf);
            } else {
                fields.insert(leaf.to_string(), value);
            }
        }
    }

    fn set_link(&mut self, prefix: &str, link: &str) {
        if link.is_empty() {
            self.links.remove(prefix);
        } else {
            self.links.insert(prefix.to_string(), link.to_string());
        }
    }

    /// Every device the two documents agree on, plus the two counts of what
    /// was left out and why.
    pub fn harvest(&self, only_protocol: Option<&str>) -> Harvest {
        let mut joined: BTreeMap<&str, Found> = BTreeMap::new();
        for (prefix, target) in &self.links {
            let Some((protocol, device_id)) = split_presence(target) else { continue };
            let found = joined.entry(target.as_str()).or_insert_with(|| Found {
                device_id: device_id.to_string(),
                protocol: protocol.to_string(),
                online: self.presence.get(target).copied(),
                ..Found::default()
            });
            found.prefixes.push(prefix.clone());
            if let Some(fields) = self.fields.get(prefix) {
                found.fill_from(fields);
            }
        }

        let mut harvest = Harvest {
            unlinked: self.presence.keys().filter(|t| !joined.contains_key(t.as_str())).count(),
            ..Harvest::default()
        };
        for found in joined.into_values() {
            if only_protocol.is_some_and(|p| p != found.protocol) || found.online.is_none() {
                continue;
            }
            if found.is_identified() {
                harvest.devices.insert(found.device_id.clone(), found);
            } else {
                harvest.unidentified += 1;
            }
        }
        harvest
    }
}

/// `APK.audio/Discovery/{protocol}/{deviceId}`, exactly two non-empty segments.
fn split_presence(topic: &str) -> Option<(&str, &str)> {
    let (protocol, device_id) = topic.strip_prefix(DISCOVERY_ROOT)?.split_once('/')?;
    if protocol.is_empty() || device_id.is_empty() || device_id.contains('/') {
        return None;
    }
    Some((protocol, device_id))
}

/// `System/Protocols/{proto}/Device/{at least one more}`.
fn device_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix(PROTOCOLS_ROOT) else { return false };
    let mut parts = rest.splitn(3, '/');
    matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(p), Some("Device"), Some(tail)) if !p.is_empty() && !tail.is_empty()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: &[u8] =
        br#"{"lastDiscovered":"2026-09-27T15:26:33.000Z","lastOffline":null,"lastOnline":"2026-09-27T15:26:33.000Z"}"#;
    const OFF: &[u8] = br#"{"lastDiscovered":"2026-09-27T05:31:57.000Z","lastOffline":"2026-09-27T05:53:05.000Z","lastOnline":"2026-09-27T05:31:57.000Z"}"#;

    #[test]
    fn a_presence_document_alone_is_not_a_device() {
        // The whole defect: every document on the bench looked like this, and
        // a sync keyed on `deviceId` skipped all of them.
        let mut d = Discovered::new();
        d.ingest("APK.audio/Discovery/visa/visa:3145J01840", ON);
        let h = d.harvest(None);
        assert!(h.devices.is_empty());
        assert_eq!(h.unlinked, 1);
    }

    #[test]
    fn leaves_joined_to_presence_are_a_device() {
        let mut d = Discovered::new();
        let p = "APK.audio/System/Protocols/dante/Device/Metro16-DANTE2AVB";
        let presence = "APK.audio/Discovery/dante/dante:00:0a:92:02:77:5b";
        d.ingest(&format!("{p}/manufacturer"), b"PreSonus");
        d.ingest(&format!("{p}/vendor"), b"-");
        d.ingest(&format!("{p}/model"), b"Audinate DCM");
        d.ingest(&format!("{p}/addresses"), b"44.44.44.184");
        d.ingest(&format!("{p}/presence_topic"), presence.as_bytes());
        d.ingest(presence, ON);
        let h = d.harvest(None);
        let found = &h.devices["dante:00:0a:92:02:77:5b"];
        assert_eq!(found.protocol, "dante");
        assert_eq!(found.make, "PreSonus");
        assert_eq!(found.model, "Audinate DCM");
        assert_eq!(found.address, "44.44.44.184");
        assert_eq!(found.online, Some(true));
        assert_eq!(found.prefixes, vec![p.to_string()]);
    }

    #[test]
    fn a_visa_document_is_read_whole() {
        let mut d = Discovered::new();
        let presence = "APK.audio/Discovery/visa/visa:CN03480580";
        d.ingest(
            "APK.audio/System/Protocols/visa/Device/Spectrum/N9340B/DevCN03480580",
            br#"{"connected":1,"device_type":"Spectrum","firmware":"A.02.07","manufacturer":"Keysight Technologies",
                "model":"N9340B","notes":"Handheld (100 kHz - 3 GHz)",
                "presence_topic":"APK.audio/Discovery/visa/visa:CN03480580",
                "resource":"USB0::0x0957::0xFFEF::CN03480580::INSTR","serial":"CN03480580","status":"identified"}"#,
        );
        d.ingest(presence, OFF);
        let found = &d.harvest(None).devices["visa:CN03480580"];
        assert_eq!(found.class, "Spectrum");
        assert_eq!(found.serial, "CN03480580");
        assert_eq!(found.firmware, "A.02.07");
        assert_eq!(found.address, "USB0::0x0957::0xFFEF::CN03480580::INSTR");
        assert_eq!(found.online, Some(false), "offline is still inventory");
    }

    #[test]
    fn a_bare_link_is_counted_not_written() {
        let mut d = Discovered::new();
        let presence = "APK.audio/Discovery/ptp/ptp:00_07_F5_FF_FE_42_06_A2-1-d44";
        d.ingest(
            "APK.audio/System/Protocols/ptp/Device/00_07_F5_FF_FE_42_06_A2-1-d44/presence_topic",
            presence.as_bytes(),
        );
        d.ingest(presence, ON);
        let h = d.harvest(None);
        assert!(h.devices.is_empty());
        assert_eq!(h.unidentified, 1);
    }

    #[test]
    fn several_prefixes_for_one_id_are_one_row() {
        let mut d = Discovered::new();
        let presence = "APK.audio/Discovery/dnssd/dnssd:44:FA:66:E4:2F:BF";
        for service in ["_ipp__tcp", "_printer__tcp"] {
            let p = format!("APK.audio/System/Protocols/dnssd/Device/{service}/Brother_HL-L2405W");
            d.ingest(&format!("{p}/presence_topic"), presence.as_bytes());
        }
        d.ingest("APK.audio/System/Protocols/dnssd/Device/_printer__tcp/Brother_HL-L2405W/name", b"Brother HL-L2405W");
        d.ingest(presence, ON);
        let h = d.harvest(None);
        assert_eq!(h.devices.len(), 1);
        assert_eq!(h.devices["dnssd:44:FA:66:E4:2F:BF"].prefixes.len(), 2);
        assert_eq!(h.devices["dnssd:44:FA:66:E4:2F:BF"].name, "Brother HL-L2405W");
    }

    #[test]
    fn readings_agents_and_other_protocols_are_left_out() {
        let mut d = Discovered::new();
        d.ingest(
            "APK.audio/System/Protocols/visa/Device/Power/66104A/Dev730-4/Reading/Read_IDN",
            br#"{"schemaVersion":1,"value":"HP","origin":"visa:66104A"}"#,
        );
        d.ingest("APK.audio/System/Protocols/visa/config", br#"{"model":"x"}"#);
        assert!(d.fields.is_empty() && d.links.is_empty());

        let p = "APK.audio/System/Protocols/midi/Device/Input/Dev0";
        let presence = "APK.audio/Discovery/midi/midi:Midi-Through";
        d.ingest(&format!("{p}/name"), b"Midi Through");
        d.ingest(&format!("{p}/presence_topic"), presence.as_bytes());
        d.ingest(presence, ON);
        assert!(d.harvest(Some("visa")).devices.is_empty());
        assert_eq!(d.harvest(Some("midi")).devices.len(), 1);
    }
}
