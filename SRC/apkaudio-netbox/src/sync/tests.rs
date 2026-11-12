// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Unit tests for [`crate::sync`].

#[test]
fn address_lists_are_stable_across_container_churn() {
    let a = "127.0.0.1, 44.44.44.168, fe80::1%veth0c86dc8, ::1, fe80::2%br-114a9b12a7ba, 172.18.0.1";
    let b = "172.18.0.1, ::1, 127.0.0.1, fe80::9%vethb6c0d9a, 44.44.44.168";
    assert_eq!(stable_addresses(a), stable_addresses(b));
    assert_eq!(stable_addresses(a), "127.0.0.1, 172.18.0.1, 44.44.44.168, ::1");
    assert_eq!(stable_addresses(&format!("reachable at {a}")), format!("reachable at {}", stable_addresses(b)));
    // not an address list: left as the hunter said it
    assert_eq!(stable_addresses("TCPIP0::10.0.0.5::inst0::INSTR"), "TCPIP0::10.0.0.5::inst0::INSTR");
    assert_eq!(stable_addresses("v1.2, build 7"), "v1.2, build 7");
}

use super::*;

fn record() -> Found {
    Found {
        address: "TCPIP0::10.0.0.5::inst0::INSTR".into(),
        class: "DMM".into(),
        device_id: "visa:HEWLETT-PACKARD.34401A.US36012345".into(),
        make: "HEWLETT-PACKARD".into(),
        model: "34401A".into(),
        protocol: "visa".into(),
        serial: "US36012345".into(),
        notes: "6.5 digit multimeter".into(),
        online: Some(true),
        prefixes: vec!["APK.audio/System/Protocols/visa/Device/DMM/34401A/DevUS36012345".into()],
        ..Found::default()
    }
}

fn found(device_id: &str, protocol: &str) -> Found {
    Found { device_id: device_id.into(), protocol: protocol.into(), ..Found::default() }
}

/// A slug is legal for NetBox whatever it was made from — the character
/// class, the case, and above all never empty.
#[test]
fn a_model_device_is_found_by_its_globalid_a_discovered_one_by_its_name() {
    let model = Found { asset_tag: "1dqWFATu5USAuPhlnrHlyI".into(), ..found("Basement TV", crate::model::MODEL_PROTOCOL) };
    assert_eq!(device_lookup(&model, "Basement TV"), ("asset_tag", "1dqWFATu5USAuPhlnrHlyI".to_string()));
    let untagged = found("Basement TV", crate::model::MODEL_PROTOCOL);
    assert_eq!(device_lookup(&untagged, "Basement TV"), ("name", "Basement TV".to_string()));
    assert_eq!(device_lookup(&record(), &record().device_id), ("name", record().device_id));
}

#[test]
fn a_slug_is_always_legal() {
    for raw in ["HEWLETT-PACKARD", "34401A", "-", "  ", "!!!", "Sony Interactive Entertainment Inc.", "0bb426e5-069e.local"] {
        let s = slug(raw);
        assert!(!s.is_empty(), "{raw:?} slugged to nothing");
        assert!(s.len() <= SLUG_MAX);
        assert!(
            s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_'),
            "{raw:?} -> {s:?} is not a NetBox slug"
        );
        assert!(!s.starts_with('-') && !s.ends_with('-'), "{raw:?} -> {s:?} has a loose dash");
    }
    assert_eq!(slug("HEWLETT-PACKARD"), "hewlett-packard");
    assert_eq!(slug("Media Player"), "media-player");
    // The make thirteen records on this bench carry.
    assert_eq!(slug("-"), "x");
}

/// A device id longer than the column is REFUSED, not truncated. Two ids
/// sharing a prefix would otherwise become one device — see the header.
#[test]
fn an_overlong_device_id_is_refused_rather_than_truncated() {
    let writer = Writer::new("http://127.0.0.1:1", "", "", "Bench", true);
    let long = format!("dnssd:{}", "a".repeat(NAME_MAX));
    let wrote = writer.write_device(&found(&long, "dnssd"));
    assert_eq!(wrote.outcome, Outcome::Refused);
    assert!(wrote.why.unwrap().contains("refusing rather than truncating"));
}

/// A record with no id cannot be a device, and says so rather than writing
/// a nameless row that nothing can ever match again.
#[test]
fn a_makeless_record_is_labelled_by_its_serial_not_its_changing_name() {
    let writer = Writer::new("http://127.0.0.1:1", "", "", "Bench", true);
    let by_ip = Found { name: "172.22.0.9".into(), serial: "02:ad:bd:21:e2:be".into(), ..found("nic:02:ad:bd:21:e2:be", "nic") };
    let by_mac = Found { name: "02_ad_bd_21_e2_be".into(), ..by_ip.clone() };
    let a = writer.device_body(&by_ip, "nic:02:ad:bd:21:e2:be", Reference::Have(1), Reference::Have(2), Reference::Have(3));
    let b = writer.device_body(&by_mac, "nic:02:ad:bd:21:e2:be", Reference::Have(1), Reference::Have(2), Reference::Have(3));
    assert_eq!(a["description"], "02:ad:bd:21:e2:be — discovered over nic");
    assert_eq!(a["description"], b["description"], "a renamed neighbour is not a changed device");
}

#[test]
fn a_record_without_an_id_is_refused() {
    let writer = Writer::new("http://127.0.0.1:1", "", "", "Bench", true);
    let wrote = writer.write_device(&Found { make: "Sony".into(), ..Found::default() });
    assert_eq!(wrote.outcome, Outcome::Refused);
    assert_eq!(wrote.device_id, "");
}

/// The body a real VISA sighting produces: id in `name`, id in
/// `asset_tag` because it fits, serial copied, provenance in comments.
#[test]
fn a_visa_record_becomes_a_device_body() {
    let writer = Writer::new("http://127.0.0.1:1", "", "", "Bench", true);
    let body = writer.device_body(&record(), "visa:HEWLETT-PACKARD.34401A.US36012345",
        Reference::Have(1), Reference::Have(2), Reference::Have(3));
    assert_eq!(body["name"], "visa:HEWLETT-PACKARD.34401A.US36012345");
    assert_eq!(body["asset_tag"], "visa:HEWLETT-PACKARD.34401A.US36012345");
    assert_eq!(body["site"], json!(1));
    assert_eq!(body["role"], json!(2));
    assert_eq!(body["device_type"], json!(3));
    assert_eq!(body["serial"], "US36012345");
    assert_eq!(body["description"], "HEWLETT-PACKARD 34401A — discovered over visa");
    let comments = body["comments"].as_str().unwrap();
    assert!(comments.contains("deviceId: visa:HEWLETT-PACKARD.34401A.US36012345"));
    assert!(comments.contains("TCPIP0::10.0.0.5::inst0::INSTR"));
    assert!(comments.contains("apkaudio-netbox"));
    assert!(comments.contains("identity: APK.audio/System/Protocols/visa/Device/DMM/34401A/DevUS36012345"));
    assert!(!comments.contains("online"), "presence must not reach a compared field");
}

/// An id past the asset-tag column leaves the field OUT rather than
/// truncating it: NetBox allows many nulls and exactly one of any value,
/// so a null is safe and a shortened tag could collide.
#[test]
fn an_id_past_the_asset_tag_column_omits_the_field() {
    let writer = Writer::new("http://127.0.0.1:1", "", "", "Bench", true);
    // 52 characters: too long for asset_tag, short enough for name.
    let id = format!("dnssd:{}", "b".repeat(46));
    assert!(id.chars().count() > ASSET_TAG_MAX && id.chars().count() <= NAME_MAX);
    let body = writer.device_body(&found(&id, "dnssd"), &id,
        Reference::Have(1), Reference::Have(2), Reference::Have(3));
    assert_eq!(body["name"], json!(id));
    assert!(!body.contains_key("asset_tag"), "a too-long id reached asset_tag");
}

/// The thirteen make-less records still become devices: the gap is named
/// rather than left null, because a device type requires a manufacturer.
#[test]
fn a_makeless_record_is_filed_under_a_named_gap() {
    let writer = Writer::new("http://127.0.0.1:1", "", "", "Bench", true);
    let raw = Found {
        make: "-".into(),
        model: "AMS2-N-42-02-E8.local".into(),
        class: "Audio Interface".into(),
        ..found("dnssd:AMS2-N-42-02-E8.local", "dnssd")
    };
    let body = writer.device_body(&raw, "dnssd:AMS2-N-42-02-E8.local",
        Reference::Have(1), Reference::Have(2), Reference::Have(3));
    // The `-` must not reach the readable label.
    assert_eq!(body["description"], "AMS2-N-42-02-E8.local — discovered over dnssd");
    assert!(!body["description"].as_str().unwrap().starts_with('-'));
}

/// Drift compares a nested reference by its id, which is what the row
/// holds and what the body sends. Getting this wrong makes every tick a
/// write.
#[test]
fn a_nested_reference_is_compared_by_id() {
    let row = json!({
        "name": "visa:x",
        "site": { "id": 1, "name": "Bench" },
        "role": { "id": 2, "name": "DMM" },
        "serial": "US36012345"
    });
    let mut desired = Map::new();
    desired.insert("name".into(), json!("visa:x"));
    desired.insert("site".into(), json!(1));
    desired.insert("role".into(), json!(2));
    desired.insert("serial".into(), json!("US36012345"));
    assert!(drift(&row, &desired).is_empty(), "an unchanged device drifted");

    desired.insert("role".into(), json!(9));
    let changes = drift(&row, &desired);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes["role"], json!(9));
}

/// A field NetBox does not hold yet is drift, not agreement. A missing
/// `asset_tag` must be written rather than read as "already right".
#[test]
fn a_field_netbox_lacks_is_drift() {
    let row = json!({ "name": "visa:x" });
    let mut desired = Map::new();
    desired.insert("asset_tag".into(), json!("visa:x"));
    assert_eq!(drift(&row, &desired).len(), 1);
}

/// Two spellings of one manufacturer are one slug, and therefore one
/// manufacturer.
///
/// THE REGRESSION THIS PINS. This bench publishes both `AGILENT
/// TECHNOLOGIES` and `Agilent Technologies`. Looking a manufacturer up by
/// NAME found neither for the second spelling, the create was attempted,
/// and NetBox refused it on the unique slug — losing one instrument out of
/// thirty-six. `ensure_named` now looks up the way NetBox enforces.
#[test]
fn two_spellings_of_one_manufacturer_share_a_slug() {
    assert_eq!(slug("AGILENT TECHNOLOGIES"), slug("Agilent Technologies"));
    assert_eq!(slug("HEWLETT-PACKARD"), slug("Hewlett-Packard"));
    assert_eq!(slug("AGILENT TECHNOLOGIES"), "agilent-technologies");
}

/// Clipping counts characters, not bytes. A byte slice through a multi-byte
/// name panics, and instrument names carry them.
#[test]
fn clipping_counts_characters_not_bytes() {
    let wide = "Ω".repeat(80);
    assert_eq!(clip(&wide, 10).chars().count(), 10);
    assert_eq!(clip("short", 10), "short");
}

/// A dry run reports what it would do and issues no id it cannot know.
///
/// THE REGRESSION THIS PINS. The first version answered `Ok(0)` here, and
/// that zero went out as a `manufacturer_id` filter on the very next
/// lookup — which NetBox rejects with a 400. A rehearsal failed on all
/// thirty-four records on this bench while a real run would have worked.
#[test]
fn a_dry_run_invents_no_id() {
    let writer = Writer::new("http://127.0.0.1:1", "", "", "Bench", true);
    assert!(writer.is_dry_run());
    assert_eq!(writer.create("dcim/sites/", &json!({})), Ok(Reference::Absent));
}

/// A device type is NOT looked up under a manufacturer that does not
/// exist. The address is unreachable on purpose: if this ever sends a
/// request, the test fails with a transport error rather than passing.
#[test]
fn an_absent_manufacturer_short_circuits_the_type_lookup() {
    let writer = Writer::new("http://127.0.0.1:1", "", "", "Bench", true);
    assert_eq!(writer.ensure_type(Reference::Absent, "34401A"), Ok(Reference::Absent));
}

/// A rehearsal whose prerequisites are all absent still reports the
/// device as a create, and still invents no id.
#[test]
fn a_rehearsal_with_nothing_in_netbox_reports_a_create() {
    let writer = Writer::new("http://127.0.0.1:1", "", "", "Bench", true);
    let wrote = writer
        .upsert_device("visa:x", ("name", "visa:x".into()), Map::new(), true)
        .expect("a pending rehearsal reaches no socket");
    assert_eq!(wrote.outcome, Outcome::Created);
    assert_eq!(wrote.id, None);
}

/// A PATCH NetBox accepted and did not apply is caught, and named.
///
/// THE DEFECT THIS PINS. `patch` used to be `.map(|_| ())` — the outcome
/// was `updated` on the strength of a 200, and DRF answers 200 after
/// silently dropping a key it will not write. So a device moved to another
/// site could be reported as moved while standing where it was, every
/// tick, for ever.
#[test]
fn a_patch_that_moved_nothing_is_not_an_update() {
    let was = json!({ "name": "visa:x", "site": { "id": 1, "display": "Bench A" } });
    let mut asked = Map::new();
    asked.insert("site".into(), json!(3));

    // NetBox echoes the device it saved, and it is still in site 1.
    let missed = unlanded(&was, &asked, &was);
    assert_eq!(missed.len(), 1);
    assert!(missed[0].contains("site"), "{missed:?}");
    assert!(missed[0].contains("still holds 1 (Bench A)"), "{missed:?}");
    assert!(missed[0].contains("asked for 3"), "{missed:?}");
}

/// A PATCH that landed says nothing at all — the old value is gone.
#[test]
fn a_patch_that_landed_is_confirmed_silently() {
    let was = json!({ "name": "visa:x", "site": { "id": 1, "display": "Bench A" } });
    let now = json!({ "name": "visa:x", "site": { "id": 3, "display": "Rack Room" } });
    let mut asked = Map::new();
    asked.insert("site".into(), json!(3));
    assert!(unlanded(&was, &asked, &now).is_empty());
}

/// A field that moved somewhere OTHER than where it was sent reads as its
/// own fault, not as "unchanged" — a second writer, or a NetBox-side rule.
#[test]
fn a_field_overruled_by_netbox_says_all_three_values() {
    let was = json!({ "site": { "id": 1, "display": "Bench A" } });
    let now = json!({ "site": { "id": 7, "display": "Storage" } });
    let mut asked = Map::new();
    asked.insert("site".into(), json!(3));
    let missed = unlanded(&was, &asked, &now);
    assert_eq!(missed.len(), 1);
    assert!(missed[0].contains("was 1 (Bench A)"), "{missed:?}");
    assert!(missed[0].contains("asked for 3"), "{missed:?}");
    assert!(missed[0].contains("now holds 7 (Storage)"), "{missed:?}");
}

/// A scalar field is confirmed the same way a reference is, and a field
/// NetBox does not hold at all is `nothing` rather than an empty string.
#[test]
fn a_dropped_scalar_field_is_caught_too() {
    let was = json!({ "serial": "US36012345" });
    let now = json!({ "serial": "US36012345" });
    let mut asked = Map::new();
    asked.insert("serial".into(), json!("US99999999"));
    asked.insert("asset_tag".into(), json!("visa:x"));
    let missed = unlanded(&was, &asked, &now);
    assert_eq!(missed.len(), 2);
    let said = missed.join(" | ");
    assert!(said.contains("still holds \"US36012345\""), "{said}");
    assert!(said.contains("asset_tag"), "{said}");
    assert!(said.contains("nothing"), "{said}");
}

/// A box with no make and no model is labelled by the name its hunter
/// gave it, rather than by nothing.
#[test]
fn a_nameonly_device_is_labelled_by_its_name() {
    let writer = Writer::new("http://127.0.0.1:1", "", "", "Bench", true);
    let raw = Found { name: "Midi Through".into(), ..found("midi:Midi-Through", "midi") };
    let body = writer.device_body(&raw, "midi:Midi-Through",
        Reference::Have(1), Reference::Have(2), Reference::Have(3));
    assert_eq!(body["description"], "Midi Through — discovered over midi");
}
