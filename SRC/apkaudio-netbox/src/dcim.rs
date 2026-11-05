// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! What is worth asking a NetBox for, and what its answers mean.
//!
//! WHAT THIS OWNS. The closed set of collections this bench cares about
//! ([`COLLECTIONS`]), the shape of each reading, and the reduction of a NetBox
//! object — which carries forty fields, half of them URLs back into the API —
//! down to the handful a display can draw. It owns no socket and no
//! credential: everything arrives through an [`api::Client`] the caller built.
//!
//! WHY THE SET IS CLOSED. NetBox 4.7 publishes over two hundred list routes.
//! Reading all of them on a timer would put the whole application's schema on
//! the bus every thirty seconds to answer a question nobody asked, and it would
//! make an added plugin silently change the size of a retained payload. The set
//! below is the DCIM and IPAM spine — where a thing is, what it is, and what
//! address it has — and adding to it is a deliberate edit here.
//!
//! EMPTY IS AN ANSWER, AND IT IS NOT ABSENCE. A fresh NetBox answers `count: 0`
//! to every route in [`COLLECTIONS`], and that is a complete, successful read
//! of an inventory nobody has filled in yet — measured against 4.7.0 on
//! 2026-09-07, when this crate was written against exactly that state. This is
//! the one place it differs from `apkaudio-trendnet`'s optional `vlans` leaf,
//! where a missing table means the firmware has no such MIB: here there is no
//! such thing as a collection that is not there, so a zero must never be
//! reported as a partial read. `inventory()` returns a row for every collection
//! including the zeroes, and that is why.
//!
//! THE BUS SPEAKS APK NAMES, AND ONE TABLE SAYS WHICH (2026-10-30 audit,
//! NETBOX #1). Every kept field is renamed from NetBox's spelling
//! (`u_height`, `device_type.manufacturer.name`, `rq-workers-running`) into an
//! APK-owned camelCase key by exactly one row of [`TABLES`], so a NetBox
//! schema change is an edit to one row here and never a change to what
//! `…/netbox/Device/…` consumers read. The VALUES are trimmed, not
//! summarised: nothing here computes a status or fills a blank, so the bus and
//! `netbox-cli`'s stdout carry the same words for the same object. Each
//! collection has a golden test (raw NetBox row in, whole APK document out).
//! The NetBox fields [`TABLES`] reads are the ones
//! `DATABASE.server.NETBOX/SRC/api_contract.json` holds the real NetBox to.

use crate::api::{Client, Error};
use serde_json::{json, Map, Value};

/// The collections this bench asks about, as `(leafName, apiPath)`.
///
/// A CLOSED SET OF EIGHT — the DCIM spine, plus the IPAM routes that answer
/// "what address is it on". Sites, racks and manufacturers are the *where*;
/// device-types and devices are the *what*; interfaces, cables and
/// ip-addresses are the *how it is connected*. See the header for why this is
/// not simply every route NetBox has.
pub const COLLECTIONS: [(&str, &str); 8] = [
    ("sites", "dcim/sites/"),
    ("racks", "dcim/racks/"),
    ("manufacturers", "dcim/manufacturers/"),
    ("deviceTypes", "dcim/device-types/"),
    ("devices", "dcim/devices/"),
    ("interfaces", "dcim/interfaces/"),
    ("cables", "dcim/cables/"),
    ("ipAddresses", "ipam/ip-addresses/"),
];

/// How many rows one page carries when a caller does not say.
///
/// Fifty rather than everything: the retained `devices` payload is read by
/// every display that subscribes, and a bench that grows to four hundred
/// devices should not quietly turn one MQTT message into a megabyte. The
/// `count` published beside the rows is the whole collection, so a display can
/// always tell it is looking at a page.
pub const DEFAULT_PAGE: usize = 50;

/// Where an APK field's value is found in a NetBox object.
#[derive(Debug, Clone, Copy)]
pub enum Source {
    /// A top-level field, as it arrives.
    Field(&'static str),
    /// A choice field `{"value", "label"}` — the LABEL, which is what NetBox's
    /// own UI renders. The `value` is not carried: nothing branches on it.
    Label(&'static str),
    /// A nested reference's `name`.
    Name(&'static str),
    /// A nested reference's `display`, else its `model` (device types have no
    /// `name`, and NetBox has answered both shapes across 4.x).
    Display(&'static str),
    /// A path through nested objects.
    Path(&'static [&'static str]),
}

/// One row of the translation: the APK name on the bus, and where NetBox keeps it.
pub type Rename = (&'static str, Source);

use Source::{Display, Field, Label, Name, Path};

/// `/api/status/`. `plugins` is added by [`status`] (the sorted key list).
pub const STATUS_FIELDS: &[Rename] = &[
    ("netboxVersion", Field("netbox-version")),
    ("fullVersion", Field("netbox-full-version")),
    ("djangoVersion", Field("django-version")),
    ("pythonVersion", Field("python-version")),
    ("hostname", Field("hostname")),
    ("rqWorkersRunning", Field("rq-workers-running")),
];

/// `dcim/sites/`.
pub const SITE_FIELDS: &[Rename] = &[
    ("id", Field("id")),
    ("name", Field("name")),
    ("slug", Field("slug")),
    ("status", Label("status")),
    ("deviceCount", Field("device_count")),
    ("rackCount", Field("rack_count")),
];

/// `dcim/racks/` — including `uHeight`, because a rack elevation is the one
/// drawing this whole inventory exists to make possible.
pub const RACK_FIELDS: &[Rename] = &[
    ("id", Field("id")),
    ("name", Field("name")),
    ("site", Name("site")),
    ("status", Label("status")),
    ("uHeight", Field("u_height")),
    ("deviceCount", Field("device_count")),
];

/// `ipam/ip-addresses/`. `assignedTo` is flattened to a name because the raw
/// field is a nested object carrying three URLs back into the API.
pub const ADDRESS_FIELDS: &[Rename] = &[
    ("id", Field("id")),
    ("address", Field("address")),
    ("family", Path(&["family", "value"])),
    ("status", Label("status")),
    ("dnsName", Field("dns_name")),
    ("assignedTo", Name("assigned_object")),
];

/// `dcim/devices/` — what a rack drawing and a device list both need. The
/// nested references are flattened HERE so no consumer follows a NetBox URL.
/// `position` is the U the device's bottom sits at, a float in NetBox 4
/// because half-U mounts exist.
pub const DEVICE_FIELDS: &[Rename] = &[
    ("id", Field("id")),
    ("name", Field("name")),
    ("status", Label("status")),
    ("site", Name("site")),
    ("rack", Name("rack")),
    ("position", Field("position")),
    ("role", Name("role")),
    ("deviceType", Display("device_type")),
    ("manufacturer", Path(&["device_type", "manufacturer", "name"])),
    ("serial", Field("serial")),
    ("primaryIp", Path(&["primary_ip", "address"])),
];

/// Every translation table, by the document it shapes — the one place a
/// NetBox field name meets an APK one.
pub const TABLES: [(&str, &[Rename]); 5] = [
    ("status", STATUS_FIELDS),
    ("sites", SITE_FIELDS),
    ("racks", RACK_FIELDS),
    ("addresses", ADDRESS_FIELDS),
    ("devices", DEVICE_FIELDS),
];

/// One value out of a NetBox object, by its [`Source`]; null when absent.
///
/// NULL RATHER THAN AN EMPTY STRING, and rather than the string "null": a
/// device that is racked nowhere and a device whose rack is called "" are
/// different facts, and a display drawing the second one has been lied to.
fn pick(row: &Value, source: Source) -> Value {
    let found = match source {
        Field(key) => row.get(key),
        Label(key) => row.get(key).and_then(|v| v.get("label")),
        Name(key) => row.get(key).and_then(|v| v.get("name")),
        Display(key) => row.get(key).and_then(|v| v.get("display").or_else(|| v.get("model"))),
        Path(keys) => keys.iter().try_fold(row, |at, key| at.get(*key)),
    };
    found.filter(|v| !v.is_null()).cloned().unwrap_or(Value::Null)
}

/// A NetBox object, translated by `table` into its APK document.
pub fn translate(row: &Value, table: &[Rename]) -> Value {
    Value::Object(table.iter().map(|(apk, source)| (apk.to_string(), pick(row, *source))).collect())
}

/// `/api/status/`, trimmed to what is worth watching.
///
/// `rqWorkersRunning` IS THE ONE TO WATCH, and it is lifted to the top level
/// rather than left inside the raw document for that reason: `Netbox-Worker`
/// can be a running, healthy container with a dead `rqworker` inside it, and
/// the symptom otherwise appears hours later as a job that never finished.
/// Zero is not an error here — reporting it is this function's whole job — so
/// it is published as a number and judged by whoever reads it.
pub fn status(client: &Client) -> Result<Value, Error> {
    let document = client.status()?;
    Ok(status_document(&document))
}

/// The `/api/status/` answer, translated — split from [`status`] so it is
/// testable with no NetBox.
pub fn status_document(document: &Value) -> Value {
    let mut out = translate(document, STATUS_FIELDS);
    out["plugins"] = plugin_names(document);
    out
}

/// How many of each collection there are — the cheapest complete answer to
/// "what is on the bench".
///
/// ONE REQUEST PER COLLECTION, each with `limit=1`, so this is eight small
/// round trips and no row bodies at all. A collection that FAILS is recorded
/// with its reason instead of being dropped: an inventory listing seven of
/// eight numbers with the eighth silently missing is worse than one that says
/// which route refused and why.
pub fn inventory(client: &Client) -> Result<Value, Error> {
    let mut counts = Map::new();
    let mut failures = Map::new();
    let mut total: u64 = 0;

    for (leaf, path) in COLLECTIONS {
        match client.count(path) {
            Ok(count) => {
                total += count;
                counts.insert(leaf.to_string(), json!(count));
            }
            Err(err) => {
                // A refusal on ONE route is not a refusal on the inventory: a
                // token can be scoped to DCIM and not IPAM, and the seven
                // routes that answered are still worth publishing.
                failures.insert(leaf.to_string(), json!(err.why()));
            }
        }
    }

    // Every route refused or failed. That is not an inventory with holes in it,
    // it is no inventory at all, and reporting it as `{}` would put the fault
    // on the display. The first reason is carried out rather than invented.
    if counts.is_empty() {
        let why = failures
            .values()
            .next()
            .and_then(Value::as_str)
            .unwrap_or("no collection could be read")
            .to_string();
        return Err(Error::Failed(why));
    }

    Ok(json!({
        "objects": total,
        "counts": Value::Object(counts),
        "unreadable": Value::Object(failures),
    }))
}

/// The device rows themselves, trimmed.
///
/// `count` is the whole collection and `devices` is one page of it — see
/// [`DEFAULT_PAGE`] for why those are allowed to differ, and note that they
/// are published side by side so nothing downstream has to guess.
pub fn devices(client: &Client, page: usize) -> Result<Value, Error> {
    let (count, rows) = client.list("dcim/devices/", page)?;
    Ok(json!({
        "count": count,
        "returned": rows.len(),
        "devices": rows.iter().map(device_row).collect::<Vec<_>>(),
    }))
}

/// How many devices one `index` carries at most: NetBox's own MAX_PAGE_SIZE
/// default. Past it the index says so (`returned < count`) like any page.
pub const INDEX_LIMIT: usize = 1000;

/// EVERY device as `[id, name]` — the `index` leaf. `devices` is a page of
/// full rows for displays; this is the whole inventory's identity for a
/// joiner (the NMOS bridge matches a discovered device to the NetBox device
/// named by its presence id, the name netbox-sync writes). ~50 bytes a device,
/// so a whole bench fits where a page of full rows could not.
pub fn device_index(client: &Client) -> Result<Value, Error> {
    let (count, rows) = client.list_fields("dcim/devices/", INDEX_LIMIT, "id,name")?;
    let pairs: Vec<Value> = rows
        .iter()
        .filter_map(|r| Some(json!([r["id"].as_u64()?, r["name"].as_str()?])))
        .collect();
    Ok(json!({ "count": count, "returned": pairs.len(), "index": pairs }))
}

/// The sites, trimmed. The coarsest *where* NetBox has, and the one a bench
/// with a single room still fills in.
pub fn sites(client: &Client, page: usize) -> Result<Value, Error> {
    let (count, rows) = client.list("dcim/sites/", page)?;
    Ok(json!({
        "count": count,
        "returned": rows.len(),
        "sites": rows.iter().map(|row| translate(row, SITE_FIELDS)).collect::<Vec<_>>(),
    }))
}

/// The racks, translated by [`RACK_FIELDS`].
pub fn racks(client: &Client, page: usize) -> Result<Value, Error> {
    let (count, rows) = client.list("dcim/racks/", page)?;
    Ok(json!({
        "count": count,
        "returned": rows.len(),
        "racks": rows.iter().map(|row| translate(row, RACK_FIELDS)).collect::<Vec<_>>(),
    }))
}

/// The IP addresses, translated by [`ADDRESS_FIELDS`].
pub fn ip_addresses(client: &Client, page: usize) -> Result<Value, Error> {
    let (count, rows) = client.list("ipam/ip-addresses/", page)?;
    Ok(json!({
        "count": count,
        "returned": rows.len(),
        "addresses": rows.iter().map(|row| translate(row, ADDRESS_FIELDS)).collect::<Vec<_>>(),
    }))
}

/// One device row, translated by [`DEVICE_FIELDS`].
fn device_row(row: &Value) -> Value {
    translate(row, DEVICE_FIELDS)
}

#[cfg(test)]
fn nested_display(row: &Value, key: &'static str) -> Value {
    pick(row, Display(key))
}

#[cfg(test)]
fn nested_label(row: &Value, key: &'static str) -> Value {
    pick(row, Label(key))
}

/// The installed plugin names, sorted. `{}` on a stock stack, which is the
/// measured state of this bench's NetBox and is worth publishing as such: a
/// plugin appearing is a change to what the API answers.
fn plugin_names(document: &Value) -> Value {
    let mut names: Vec<&str> = document
        .get("plugins")
        .and_then(Value::as_object)
        .map(|map| map.keys().map(String::as_str).collect())
        .unwrap_or_default();
    names.sort_unstable();
    json!(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The set is closed, it is eight, and no two leaves share a name — a
    /// duplicate would make a published payload silently overwrite a sibling.
    #[test]
    fn the_collection_set_is_closed_and_distinct() {
        let mut leaves: Vec<&str> = COLLECTIONS.iter().map(|(leaf, _)| *leaf).collect();
        let total = leaves.len();
        leaves.sort_unstable();
        leaves.dedup();
        assert_eq!(leaves.len(), total, "two collections share a leaf name");

        let mut paths: Vec<&str> = COLLECTIONS.iter().map(|(_, path)| *path).collect();
        paths.sort_unstable();
        paths.dedup();
        assert_eq!(paths.len(), total, "two collections share an API path");
    }

    /// Every path is written the way `api::Client::url_for` expects: from the
    /// API root, no leading slash, no `api/` prefix of its own.
    #[test]
    fn every_path_is_written_from_the_api_root() {
        for (leaf, path) in COLLECTIONS {
            assert!(!path.starts_with('/'), "{leaf}: {path} has a leading slash");
            assert!(!path.starts_with("api/"), "{leaf}: {path} repeats the api root");
            assert!(path.ends_with('/'), "{leaf}: {path} is missing its trailing slash");
        }
    }

    /// A device with every reference populated flattens to display strings and
    /// keeps nothing nested. This is the row a rack drawing is made of.
    #[test]
    fn a_full_device_row_flattens_to_strings() {
        let raw = json!({
            "id": 7,
            "name": "APK-SW-01",
            "status": { "value": "active", "label": "Active" },
            "site": { "id": 1, "name": "Bench", "url": "http://x/api/dcim/sites/1/" },
            "rack": { "id": 2, "name": "Rack A" },
            "position": 12.5,
            "role": { "id": 3, "name": "Switch" },
            "device_type": {
                "id": 4,
                "model": "M4350-12X12F",
                "display": "Netgear M4350-12X12F",
                "manufacturer": { "id": 5, "name": "Netgear" }
            },
            "serial": "ABC123",
            "primary_ip": { "id": 6, "address": "10.201.100.190/24" }
        });
        let row = device_row(&raw);
        assert_eq!(row["name"], "APK-SW-01");
        assert_eq!(row["status"], "Active");
        assert_eq!(row["site"], "Bench");
        assert_eq!(row["rack"], "Rack A");
        assert_eq!(row["position"], 12.5);
        assert_eq!(row["role"], "Switch");
        assert_eq!(row["deviceType"], "Netgear M4350-12X12F");
        assert_eq!(row["manufacturer"], "Netgear");
        assert_eq!(row["primaryIp"], "10.201.100.190/24");
        // Nothing nested survived: a consumer never has to follow a NetBox URL.
        for (_, value) in row.as_object().unwrap() {
            assert!(!value.is_object(), "a nested reference reached the payload");
        }
    }

    /// A device that is racked nowhere says null, not "" and not "null". The
    /// two are different facts and a drawing made from the second is wrong.
    #[test]
    fn an_unracked_device_says_null_rather_than_empty() {
        let raw = json!({ "id": 1, "name": "loose", "rack": null, "site": null });
        let row = device_row(&raw);
        assert!(row["rack"].is_null());
        assert!(row["site"].is_null());
        assert!(row["position"].is_null());
        assert_ne!(row["rack"], "");
    }

    /// A device type with no `display` falls back to `model` rather than to
    /// null — NetBox has answered both shapes across 4.x.
    #[test]
    fn a_device_type_without_display_falls_back_to_model() {
        let raw = json!({ "device_type": { "model": "TEG-240WS" } });
        assert_eq!(nested_display(&raw, "device_type"), "TEG-240WS");
    }

    /// A choice field yields its label, which is what NetBox's own UI renders.
    #[test]
    fn a_choice_field_yields_the_label_netbox_renders() {
        let raw = json!({ "status": { "value": "offline", "label": "Offline" } });
        assert_eq!(nested_label(&raw, "status"), "Offline");
        assert!(nested_label(&raw, "absent").is_null());
    }

    /// A stock stack has no plugins, and that is `[]` rather than null — the
    /// measured state of this bench's NetBox 4.7.0.
    #[test]
    fn a_stock_stack_publishes_no_plugins() {
        assert_eq!(plugin_names(&json!({ "plugins": {} })), json!([] as [&str; 0]));
        assert_eq!(plugin_names(&json!({})), json!([] as [&str; 0]));
        assert_eq!(
            plugin_names(&json!({ "plugins": { "zed": "1", "abc": "2" } })),
            json!(["abc", "zed"])
        );
    }

    // ---- golden tests: one per translated collection (audit NETBOX #1) ----
    // A raw NetBox 4.7 row in (with the URLs and extra fields NetBox sends),
    // the WHOLE APK document out. A NetBox rename breaks exactly one of these
    // and is fixed by one row of `TABLES`; a bus rename breaks it too, which is
    // the point — the bus shape is a contract.

    #[test]
    fn golden_status() {
        let raw = json!({
            "netbox-version": "4.7.0", "netbox-full-version": "4.7.0-Docker-3.4.1",
            "django-version": "5.2.6", "python-version": "3.12.3",
            "hostname": "Netbox-App", "rq-workers-running": 1,
            "plugins": { "netbox_topology_views": "4.2.0" }, "installed-apps": { "django": "5.2.6" }
        });
        assert_eq!(status_document(&raw), json!({
            "netboxVersion": "4.7.0", "fullVersion": "4.7.0-Docker-3.4.1",
            "djangoVersion": "5.2.6", "pythonVersion": "3.12.3",
            "hostname": "Netbox-App", "rqWorkersRunning": 1,
            "plugins": ["netbox_topology_views"]
        }));
    }

    #[test]
    fn golden_site() {
        let raw = json!({
            "id": 1, "url": "http://x/api/dcim/sites/1/", "display": "APK Bench",
            "name": "APK Bench", "slug": "apk-bench",
            "status": { "value": "active", "label": "Active" },
            "device_count": 13, "rack_count": 2, "tenant": null
        });
        assert_eq!(translate(&raw, SITE_FIELDS), json!({
            "id": 1, "name": "APK Bench", "slug": "apk-bench", "status": "Active",
            "deviceCount": 13, "rackCount": 2
        }));
    }

    #[test]
    fn golden_rack() {
        let raw = json!({
            "id": 2, "url": "http://x/api/dcim/racks/2/", "name": "Rack A",
            "site": { "id": 1, "url": "http://x/api/dcim/sites/1/", "name": "APK Bench", "slug": "apk-bench" },
            "status": { "value": "active", "label": "Active" },
            "u_height": 42, "device_count": 7, "starting_unit": 1
        });
        assert_eq!(translate(&raw, RACK_FIELDS), json!({
            "id": 2, "name": "Rack A", "site": "APK Bench", "status": "Active",
            "uHeight": 42, "deviceCount": 7
        }));
    }

    #[test]
    fn golden_ip_address() {
        let raw = json!({
            "id": 9, "url": "http://x/api/ipam/ip-addresses/9/", "address": "10.201.100.190/24",
            "family": { "value": 4, "label": "IPv4" },
            "status": { "value": "active", "label": "Active" },
            "dns_name": "apk-sw-01.bench",
            "assigned_object": { "id": 3, "url": "http://x/api/dcim/interfaces/3/", "name": "eth0", "device": { "name": "APK-SW-01" } }
        });
        assert_eq!(translate(&raw, ADDRESS_FIELDS), json!({
            "id": 9, "address": "10.201.100.190/24", "family": 4, "status": "Active",
            "dnsName": "apk-sw-01.bench", "assignedTo": "eth0"
        }));
    }

    #[test]
    fn golden_device() {
        let raw = json!({
            "id": 7, "url": "http://x/api/dcim/devices/7/", "name": "APK-SW-01",
            "status": { "value": "active", "label": "Active" },
            "site": { "id": 1, "name": "APK Bench" }, "rack": { "id": 2, "name": "Rack A" },
            "position": 12.5, "role": { "id": 3, "name": "Switch" },
            "device_type": { "id": 4, "model": "TEG-240WS", "display": "TRENDnet TEG-240WS",
                             "manufacturer": { "id": 5, "name": "TRENDnet" } },
            "serial": "CA2304000123", "asset_tag": null,
            "primary_ip": { "id": 9, "address": "10.201.100.190/24" }, "custom_fields": {}
        });
        assert_eq!(device_row(&raw), json!({
            "id": 7, "name": "APK-SW-01", "status": "Active", "site": "APK Bench", "rack": "Rack A",
            "position": 12.5, "role": "Switch", "deviceType": "TRENDnet TEG-240WS",
            "manufacturer": "TRENDnet", "serial": "CA2304000123", "primaryIp": "10.201.100.190/24"
        }));
    }

    /// The APK side of every table is the house spelling — camelCase, no
    /// NetBox `_`/`-` leaking through — and no table names a key twice.
    #[test]
    fn every_bus_name_is_apk_owned_and_unique() {
        for (doc, table) in TABLES {
            let mut names: Vec<&str> = table.iter().map(|(apk, _)| *apk).collect();
            for name in &names {
                assert!(
                    name.chars().all(|c| c.is_ascii_alphanumeric()) && name.starts_with(|c: char| c.is_ascii_lowercase()),
                    "{doc}.{name} is not an APK camelCase name"
                );
            }
            let total = names.len();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), total, "{doc} names a bus key twice");
        }
    }
}
