// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The SITE MODEL as a NetBox source — `netbox-sync --from-model <url>`
//! (IFC-CORE-DELTAS network-discovery-5).
//!
//! WHAT THIS READS. `GET /api/bim/site.json` (DATABASE.server.BIM
//! `bim/site_json.py`): the site's IFC4X3 model rendered as JSON, keyed by
//! IfcGlobalId — devices with their DATA interfaces, the cables between them,
//! the planned VLANs and prefixes. This crate gets no STEP parser and the BIM
//! server stays stdlib: the JSON IS the model, said without STEP.
//!
//! WHAT IT WRITES, in the order NetBox needs (a cable names two interfaces, an
//! interface names its device): devices → interfaces → cables → VLANs →
//! prefixes, every one get-or-create through [`Writer`], so a second run
//! writes nothing. Nothing is deleted and NetBox never writes back into the
//! model — the reverse direction is a person's decision.
//!
//! | site.json | NetBox |
//! |---|---|
//! | device (IFC occurrence) | `dcim/devices`: name = the BIM instance name (the occurrence's Name), else `device_id` (APK_Identity.DeviceId, serial-based), else the GlobalId; asset_tag = GlobalId; serial |
//! | its type's manufacturer / model | `dcim/manufacturers`, `dcim/device-types` |
//! | its type's category | `dcim/device-roles` |
//! | interface (DATA IfcDistributionPort) | `dcim/interfaces`: name, type `other`, description `ifc:<GlobalId>` |
//! | cable (IfcRelConnectsPorts, through an IfcCableSegment when real) | `dcim/cables` between the two interfaces, label = tag else id |
//! | vlan (IfcDistributionSystem VLAN) | `ipam/vlans`: vid, name, site |
//! | prefix (nested SUBNET system) | `ipam/prefixes`: prefix, vlan, scope = the site |
//!
//! NAMED BY THE BIM INSTANCE (owner 2026-11-06, ROAD-3598 answer 5). A model
//! device's NetBox name is the name its BIM instance carries (`Basement TV`,
//! `inputs 1-8`) — what a person called it on the bench. A name the model
//! gives two devices, or one past the column, is no name: each such device
//! falls back to its DeviceId, else its GlobalId, so the result never depends
//! on the order the model lists them. The row is FOUND by its asset tag (the
//! GlobalId, which never changes) before its name, so renaming the instance
//! renames the row instead of filing a second one. The DeviceId still rides in
//! the comments (`device: …`), the join to the discovered row.
//!
//! An address is never identity: nothing here keys on one, and the model holds
//! none but the PLANNED prefixes.

use crate::api::Error;
use crate::discovered::Found;
use crate::sync::{Outcome, Reference, Wrote, Writer};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The protocol word a model device carries in place of a hunter's.
pub const MODEL_PROTOCOL: &str = "ifc-model";
/// The document `GET /api/bim/site.json` answers.
pub const SITE_SCHEMA: &str = "apk.bim.site-json/1";
/// NetBox's device-name column (the same 64 `sync::NAME_MAX` measures).
const NAME_MAX: usize = 64;

/// One interface of a model device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    pub guid: String,
    pub name: String,
}

/// One device of the model, ready for [`Writer::write_device`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub guid: String,
    pub found: Found,
    pub interfaces: Vec<Interface>,
}

/// One cable: two interfaces, by GlobalId.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cable {
    pub guid: String,
    pub label: String,
    pub a: String,
    pub b: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vlan {
    pub guid: String,
    pub vid: u64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefix {
    pub guid: String,
    pub prefix: String,
    pub vlan: Option<u64>,
    pub name: String,
}

/// The model, as NetBox will be told it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Site {
    pub devices: Vec<Device>,
    pub cables: Vec<Cable>,
    pub vlans: Vec<Vlan>,
    pub prefixes: Vec<Prefix>,
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string()
}

fn fits(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= NAME_MAX
}

/// The NetBox name of a model device: its BIM instance name when that is
/// `unique` in the model and fits the column; else its serial-based DeviceId
/// when it fits; else its GlobalId (22 characters, never an address).
pub fn netbox_name(instance: &str, unique: bool, device_id: &str, guid: &str) -> String {
    if unique && fits(instance) {
        instance.to_string()
    } else if fits(device_id) {
        device_id.to_string()
    } else {
        guid.to_string()
    }
}

/// Read `site.json` into what NetBox will be told. Refuses anything but the
/// BIM's own `apk.bim.site-json/1` rather than guessing at a shape.
pub fn parse(doc: &Value) -> Result<Site, String> {
    let schema = text(doc, "schema");
    if schema != SITE_SCHEMA {
        return Err(format!("not a site model: schema {schema:?}, want {SITE_SCHEMA:?}"));
    }
    let types: BTreeMap<String, &Value> = doc["types"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| (text(t, "guid"), t))
        .collect();
    let mut site = Site::default();
    // how many devices carry each instance name: a shared name names none of them
    let mut named: BTreeMap<String, usize> = BTreeMap::new();
    for d in doc["devices"].as_array().into_iter().flatten() {
        if !text(d, "guid").is_empty() {
            *named.entry(text(d, "name")).or_default() += 1;
        }
    }
    let mut iface_of: BTreeMap<String, String> = BTreeMap::new(); // interface guid -> device guid
    for d in doc["devices"].as_array().into_iter().flatten() {
        let guid = text(d, "guid");
        if guid.is_empty() {
            continue;
        }
        let ty = types.get(&text(d, "type")).copied().unwrap_or(&Value::Null);
        let pick = |key: &str| {
            let own = text(d, key);
            if own.is_empty() { text(ty, key) } else { own }
        };
        let instance = text(d, "name");
        let device_id = text(d, "device_id");
        let name = netbox_name(&instance, named.get(&instance) == Some(&1), &device_id, &guid);
        let found = Found {
            device_id: name,
            protocol: MODEL_PROTOCOL.to_string(),
            make: pick("manufacturer"),
            model: pick("model"),
            class: text(ty, "category"),
            name: instance,
            serial: text(d, "serial"),
            asset_tag: guid.clone(),
            notes: [("ifc", guid.as_str()), ("part", text(d, "part").as_str()), ("tag", text(d, "tag").as_str()),
                    ("device", device_id.as_str())]
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join("; "),
            prefixes: vec![format!("ifc:{guid}")],
            ..Found::default()
        };
        let mut interfaces = Vec::new();
        for i in d["interfaces"].as_array().into_iter().flatten() {
            let ig = text(i, "guid");
            if ig.is_empty() {
                continue;
            }
            iface_of.insert(ig.clone(), guid.clone());
            interfaces.push(Interface { guid: ig, name: text(i, "name") });
        }
        site.devices.push(Device { guid, found, interfaces });
    }
    for c in doc["cables"].as_array().into_iter().flatten() {
        let a = text(&c["a"], "interface");
        let b = text(&c["b"], "interface");
        // a cable reaches NetBox only between two interfaces it is also told about
        if !iface_of.contains_key(&a) || !iface_of.contains_key(&b) || a == b {
            continue;
        }
        let tag = text(c, "tag");
        site.cables.push(Cable { guid: text(c, "guid"), label: if tag.is_empty() { text(c, "id") } else { tag }, a, b });
    }
    for v in doc["vlans"].as_array().into_iter().flatten() {
        if let Some(vid) = v["vid"].as_u64() {
            site.vlans.push(Vlan { guid: text(v, "guid"), vid, name: text(v, "name") });
        }
    }
    for p in doc["prefixes"].as_array().into_iter().flatten() {
        let prefix = text(p, "prefix");
        if !prefix.is_empty() {
            site.prefixes.push(Prefix { guid: text(p, "guid"), prefix, vlan: p["vlan"].as_u64(), name: text(p, "name") });
        }
    }
    Ok(site)
}

// ---- the bodies NetBox is sent (pure: the golden tests hold them) ----------------------------------

pub fn interface_body(device: u64, iface: &Interface) -> Value {
    json!({ "device": device, "name": iface.name, "type": "other", "description": format!("ifc:{}", iface.guid) })
}

pub fn cable_body(a: u64, b: u64, cable: &Cable) -> Value {
    json!({
        "a_terminations": [{ "object_type": "dcim.interface", "object_id": a }],
        "b_terminations": [{ "object_type": "dcim.interface", "object_id": b }],
        "label": cable.label,
        "description": format!("ifc:{}", cable.guid),
    })
}

pub fn vlan_body(site: u64, vlan: &Vlan) -> Value {
    let name = if vlan.name.is_empty() { format!("VLAN {}", vlan.vid) } else { vlan.name.clone() };
    json!({ "site": site, "vid": vlan.vid, "name": name, "status": "active", "description": format!("ifc:{}", vlan.guid) })
}

pub fn prefix_body(site: u64, vlan: Option<u64>, prefix: &Prefix) -> Value {
    let mut body = json!({
        "prefix": prefix.prefix, "status": "active", "scope_type": "dcim.site", "scope_id": site,
        "description": format!("ifc:{}", prefix.guid),
    });
    if let Some(v) = vlan {
        body["vlan"] = json!(v);
    }
    body
}

// ---- the writes ------------------------------------------------------------------------------------

fn wrote(what: String, outcome: Outcome, id: Option<u64>, why: Option<String>) -> Wrote {
    Wrote { device_id: what, outcome, id, why }
}

fn from(what: &str, r: Result<(Reference, bool), Error>) -> Wrote {
    match r {
        Ok((Reference::Have(id), created)) => wrote(what.into(), if created { Outcome::Created } else { Outcome::Unchanged }, Some(id), None),
        Ok((Reference::Absent, _)) => wrote(what.into(), Outcome::Created, None, Some("dry run: would create".into())),
        Err(err) => wrote(what.into(), Outcome::Refused, None, Some(err.why().to_string())),
    }
}

/// Everything one `--from-model` run did, in write order.
#[derive(Debug, Default)]
pub struct Run {
    pub devices: Vec<Wrote>,
    pub interfaces: Vec<Wrote>,
    pub cables: Vec<Wrote>,
    pub vlans: Vec<Wrote>,
    pub prefixes: Vec<Wrote>,
}

impl Run {
    pub fn refused(&self) -> usize {
        [&self.devices, &self.interfaces, &self.cables, &self.vlans, &self.prefixes]
            .iter()
            .flat_map(|w| w.iter())
            .filter(|w| w.outcome == Outcome::Refused)
            .count()
    }

    pub fn to_json(&self) -> Value {
        let list = |w: &Vec<Wrote>| w.iter().map(Wrote::to_json).collect::<Vec<_>>();
        json!({
            "devices": list(&self.devices), "interfaces": list(&self.interfaces), "cables": list(&self.cables),
            "vlans": list(&self.vlans), "prefixes": list(&self.prefixes),
        })
    }
}

/// Write the model into NetBox: devices → interfaces → cables → VLANs → prefixes.
pub fn write(writer: &Writer, site: &Site) -> Run {
    let mut run = Run::default();
    let mut iface_id: BTreeMap<&str, u64> = BTreeMap::new();
    for d in &site.devices {
        let w = writer.write_device(&d.found);
        let dev = w.id;
        run.devices.push(w);
        for i in &d.interfaces {
            let what = format!("{} {}", d.found.device_id, i.name);
            let r = match dev {
                Some(dev) => writer.ensure_filtered(
                    "dcim/interfaces/",
                    &[("device_id", dev.to_string().as_str()), ("name", i.name.as_str())],
                    &interface_body(dev, i),
                ),
                None => Ok((Reference::Absent, false)),
            };
            if let Ok((Reference::Have(id), _)) = r {
                iface_id.insert(i.guid.as_str(), id);
            }
            run.interfaces.push(from(&what, r));
        }
    }
    for c in &site.cables {
        let what = format!("cable {}", c.label);
        let (Some(a), Some(b)) = (iface_id.get(c.a.as_str()), iface_id.get(c.b.as_str())) else {
            run.cables.push(wrote(what, Outcome::Created, None, Some("dry run: would cable its two interfaces".into())));
            continue;
        };
        run.cables.push(match writer.cable_between(*a, *b, &cable_body(*a, *b, c)) {
            Ok((r, created)) => from(&what, Ok((r, created))),
            Err(err) => wrote(what, Outcome::Refused, None, Some(err.why().to_string())),
        });
    }
    let site_ref = writer.site_ref();
    let mut vlan_id: BTreeMap<u64, u64> = BTreeMap::new();
    for v in &site.vlans {
        let what = format!("vlan {}", v.vid);
        let r = match &site_ref {
            Ok(Reference::Have(s)) => {
                writer.ensure_filtered("ipam/vlans/", &[("site_id", s.to_string().as_str()), ("vid", v.vid.to_string().as_str())], &vlan_body(*s, v))
            }
            Ok(Reference::Absent) => Ok((Reference::Absent, false)),
            Err(err) => Err(Error::Failed(err.why().to_string())),
        };
        if let Ok((Reference::Have(id), _)) = r {
            vlan_id.insert(v.vid, id);
        }
        run.vlans.push(from(&what, r));
    }
    for p in &site.prefixes {
        let what = format!("prefix {}", p.prefix);
        let r = match &site_ref {
            Ok(Reference::Have(s)) => writer.ensure_filtered(
                "ipam/prefixes/",
                &[("prefix", p.prefix.as_str()), ("site_id", s.to_string().as_str())],
                &prefix_body(*s, p.vlan.and_then(|v| vlan_id.get(&v).copied()), p),
            ),
            Ok(Reference::Absent) => Ok((Reference::Absent, false)),
            Err(err) => Err(Error::Failed(err.why().to_string())),
        };
        run.prefixes.push(from(&what, r));
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    // DATABASE.server.BIM `site_json.project(bench_ifc.build(doc, library, registry))` of a three-box bench
    // (U6 / U7 / U13 of the seed, one cabled + one assumed link, VLAN 10 + 30, subnet 10.10.10.0/24, an AES67
    // stream) plus one registry 34401A; its .ifc validated with IfcOpenShell, 0 schema + EXPRESS statements.
    const SITE: &str = include_str!("../tests/fixtures/site-model.json");

    fn site() -> Site {
        parse(&serde_json::from_str(SITE).unwrap()).unwrap()
    }

    #[test]
    fn the_fixture_is_the_bims_projection() {
        let doc: Value = serde_json::from_str(SITE).unwrap();
        assert_eq!(doc["schema"], SITE_SCHEMA);
        assert_eq!(doc["ifc_schema"], "IFC4X3_ADD2");
    }

    #[test]
    fn a_foreign_document_is_refused() {
        assert!(parse(&json!({"schema": "something/1"})).is_err());
        assert!(parse(&json!({})).is_err());
    }

    #[test]
    fn devices_are_named_by_their_bim_instance_and_tagged_by_globalid() {
        let s = site();
        assert_eq!(s.devices.len(), 4);
        for d in &s.devices {
            assert_eq!(d.found.asset_tag, d.guid);
            assert_eq!(d.found.protocol, MODEL_PROTOCOL);
            assert_eq!(d.guid.chars().count(), 22);
        }
        let names: Vec<(&str, &str)> =
            s.devices.iter().map(|d| (d.found.device_id.as_str(), d.found.name.as_str())).collect();
        // the three bench instances by the names the bench gave them; the unnamed registry 34401A by its GlobalId
        assert_eq!(&names[..3], &[("inputs 1-8", "inputs 1-8"), ("Basement TV", "Basement TV"), ("Living Room", "Living Room")]);
        assert_eq!(s.devices[3].found.device_id, s.devices[3].guid);
        let cast = s.devices.iter().find(|d| d.found.serial == "CAST0007").unwrap();
        assert_eq!(cast.found.make, "Google");
        assert!(cast.found.notes.contains("tag: U7"), "{}", cast.found.notes);
    }

    #[test]
    fn a_name_falls_back_to_the_device_id_then_the_globalid() {
        let g = "2Jc9F5s$TMKvItR71QbUnw";
        assert_eq!(netbox_name("Rack DMM", true, "visa:MY0001", g), "Rack DMM");
        assert_eq!(netbox_name("", true, "visa:MY0001", g), "visa:MY0001");
        assert_eq!(netbox_name("Rack DMM", false, "visa:MY0001", g), "visa:MY0001");
        assert_eq!(netbox_name(&"x".repeat(65), true, "visa:MY0001", g), "visa:MY0001");
        assert_eq!(netbox_name("Rack DMM", false, &"x".repeat(65), g), g);
        assert_eq!(netbox_name("", true, "", g), g);
    }

    #[test]
    fn a_name_two_instances_share_names_neither() {
        let doc = json!({"schema": SITE_SCHEMA, "devices": [
            {"guid": "0000000000000000000001", "name": "Stage Box", "device_id": "serial:a:b:1"},
            {"guid": "0000000000000000000002", "name": "Stage Box"},
            {"guid": "0000000000000000000003", "name": "FOH"},
        ]});
        let s = parse(&doc).unwrap();
        let names: Vec<&str> = s.devices.iter().map(|d| d.found.device_id.as_str()).collect();
        assert_eq!(names, vec!["serial:a:b:1", "0000000000000000000002", "FOH"]);
        assert!(s.devices[0].found.notes.contains("device: serial:a:b:1"));
        assert_eq!(s.devices[0].found.name, "Stage Box");
    }

    #[test]
    fn no_address_ever_reaches_a_device() {
        for d in site().devices {
            for v in [&d.found.device_id, &d.found.name, &d.found.notes, &d.found.address] {
                assert!(!v.split(|c: char| !c.is_ascii_digit() && c != '.').any(|w| w.split('.').count() == 4), "{v}");
            }
        }
    }

    #[test]
    fn golden_bodies() {
        let s = site();
        let u7 = s.devices.iter().find(|d| d.found.serial == "CAST0007").unwrap();
        assert_eq!(
            interface_body(7, &u7.interfaces[0]),
            json!({"device": 7, "name": "LAN C1", "type": "other", "description": format!("ifc:{}", u7.interfaces[0].guid)})
        );
        let w001 = s.cables.iter().find(|c| c.label == "W-001").unwrap();
        assert_eq!(
            cable_body(11, 12, w001),
            json!({"a_terminations": [{"object_type": "dcim.interface", "object_id": 11}],
                   "b_terminations": [{"object_type": "dcim.interface", "object_id": 12}],
                   "label": "W-001", "description": format!("ifc:{}", w001.guid)})
        );
        assert_eq!(s.cables.len(), 2);
        assert_eq!(s.cables.iter().find(|c| c.label == "L2").map(|c| c.b == s.devices[2].interfaces[0].guid), Some(true));
        let v10 = s.vlans.iter().find(|v| v.vid == 10).unwrap();
        assert_eq!(
            vlan_body(3, v10),
            json!({"site": 3, "vid": 10, "name": "Dante Primary Audio", "status": "active", "description": format!("ifc:{}", v10.guid)})
        );
        assert_eq!(s.vlans.iter().map(|v| v.vid).collect::<Vec<_>>(), vec![10, 30]);
        let p = &s.prefixes[0];
        assert_eq!((p.prefix.as_str(), p.vlan), ("10.10.10.0/24", Some(10)));
        assert_eq!(
            prefix_body(3, Some(41), p),
            json!({"prefix": "10.10.10.0/24", "status": "active", "scope_type": "dcim.site", "scope_id": 3,
                   "vlan": 41, "description": format!("ifc:{}", p.guid)})
        );
    }

    #[test]
    fn a_dry_run_posts_nothing_and_counts_every_object() {
        // a DRY-RUN writer at an address nothing answers: every lookup fails, nothing is posted, every object is reported
        let writer = Writer::new("http://127.0.0.1:9", "", "", "APK Bench", true);
        let run = write(&writer, &site());
        assert_eq!(run.devices.len(), 4);
        assert_eq!(run.interfaces.len(), 5);
        assert_eq!(run.cables.len(), 2);
        assert_eq!(run.vlans.len(), 2);
        assert_eq!(run.prefixes.len(), 1);
        assert!(run.cables.iter().all(|w| w.id.is_none()));
    }
}
