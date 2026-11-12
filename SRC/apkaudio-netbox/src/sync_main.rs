// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `netbox-sync` — every discovered instrument on this bench, written into
//! NetBox as a device.
//!
//! WHAT THIS OWNS. Two broker subscriptions — the presence documents and the
//! identity subtree beside them — the drain that decides when the retained
//! backlog has been seen, and the summary it prints. The join is
//! `discovered.rs`; the mapping is `sync::Writer`, and every write goes
//! through it.
//!
//! ## Why it reads the bus and not the hunters
//!
//! Thirteen agents discover things on this bench — dnssd, chromecast, visa,
//! ptp, avb, printers, appletv, playstation — and every one of them publishes
//! the same TWO things, retained: its presence at
//! `APK.audio/Discovery/{protocol}/{deviceId}` (status only since
//! PLAN-3318.01) and its identity under
//! `APK.audio/System/Protocols/{proto}/Device/…`, tied by a `presence_topic`
//! link the plugin runner writes. A program that instead asked each hunter
//! directly would be a fourteenth opinion about what a sighting is, and would
//! need a new integration for every protocol added. Reading the bus means a
//! hunter written next year lands in NetBox with no change here.
//!
//! Reading the presence topic ALONE is what this binary did until
//! PLAN-3367.01, and it wrote nothing: every document had lost its `deviceId`,
//! every one was skipped with a warning, and the run reported zero.
//!
//! ## Retained means the backlog arrives at once
//!
//! Every one of those topics is retained, so subscribing delivers the whole
//! known bench in a burst. That is why every run is a DRAIN, not a poll —
//! there is no loop and no `--once` flag: it takes what arrives, waits
//! `--settle` seconds after the last RETAINED message (bounded by
//! `--deadline`), writes it, and exits. Only a retained message moves the clock —
//! the identity subtree also carries every VISA reading live, and a drain that
//! waited for the bus to go quiet would wait for the deadline every time. Without a settle window a subscriber
//! reliably sees the first few records and exits before the rest arrive — a
//! sync that silently does a third of its job.
//!
//! ## It writes, so it is deliberately hard to run by accident
//!
//! This is the only binary in the crate that changes NetBox. It needs
//! `NETBOX_API_TOKEN_WRITE`; the read key answers 403 to a POST, measured on
//! this bench, so running it with the wrong key fails loudly rather than
//! appearing to work. **`--dry-run` is the default posture of anybody sane**
//! and it is one flag away: it resolves every record, reports exactly what it
//! would create or change, and sends nothing.
//!
//! ## What it will never do
//!
//! It does not delete, and it does not retire a device that stopped being
//! discovered. A quiet network is not an empty rack — see `sync.rs`'s header.

use apkaudio_netbox::api;
use apkaudio_netbox::discovered::{Discovered, Found, Harvest, IDENTITY_WILDCARD, PRESENCE_WILDCARD};
use apkaudio_netbox::sync::{Outcome, Writer, Wrote};
use clap::Parser;
use rumqttc::{Event, Packet, QoS};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(name = "netbox-sync")]
#[command(about = "Write every discovered instrument on the DataBus into NetBox as a device")]
struct Cli {
    /// The NetBox base URL. Default: `$NETBOX_URL`, else `config.ini [netbox] base_url`.
    #[arg(long, default_value_t = apkaudio_netbox::settings::base_url())]
    netbox: String,

    /// Broker host. Defaults to `MQTT_HOST`, read the way every plugin reads
    /// it (`apk_plugin_runner::broker_address()`), so this one-shot and the
    /// agents it reads dial the same broker with no host written here.
    #[arg(long)]
    broker: Option<String>,

    /// Broker port. Defaults to `MQTT_PORT` the same way.
    ///
    /// 1883 IS THE ONE CARRYING DISCOVERY on this bench — `Storage-Broker`,
    /// published on all interfaces. The two Mosquittos on 1884 and 1885 are the
    /// portal's and the manager's and carry no `Discovery/` tree, so a sync
    /// pointed at either finds nothing and correctly reports zero.
    #[arg(long)]
    broker_port: Option<u16>,

    /// The NetBox site everything discovered here is filed under.
    ///
    /// ONE SITE FOR THE BENCH. A site in NetBox is a physical place, and the
    /// protocol a thing was found over is not one — that goes on the device's
    /// own description.
    #[arg(long, default_value = "APK Bench")]
    site: String,

    /// Seconds of quiet that mean the retained burst is over. See the header:
    /// without this a drain reliably does a fraction of its job.
    #[arg(long, default_value_t = 3)]
    settle: u64,

    /// Give up waiting after this many seconds even if records keep arriving.
    #[arg(long, default_value_t = 60)]
    deadline: u64,

    /// Resolve and report, but send nothing. The safe way to see what a run
    /// would do — and the right first thing to run.
    #[arg(long)]
    dry_run: bool,

    /// Only this protocol. `--protocol visa` syncs the instruments and leaves
    /// the Chromecasts alone.
    #[arg(long)]
    protocol: Option<String>,

    /// Never write devices of these protocols (comma-separated or repeated).
    /// Replaces config.ini `[netbox] sync_skip_protocols`, which by default
    /// keeps NMOS registry echoes and simulators out of the inventory.
    #[arg(long = "skip-protocol", value_delimiter = ',')]
    skip_protocol: Vec<String>,

    /// With no write token, say so and exit 0 instead of failing.
    ///
    /// FOR THE COMPOSE ONE-SHOT ONLY. DockTor starts every declared role on a
    /// bench by default (`K8/_common.sh`, "SOME ROLES NEED A VALUE"), so this
    /// container runs on benches that never exported a write token. There the
    /// absent token is a thing not configured, not a run that failed — the
    /// same answer the puck gives when no SpaceNavigator is plugged in: started,
    /// looked, nothing to do, `Exited (0)`. A person typing `netbox-sync`
    /// without the flag still gets the loud exit 1.
    #[arg(long)]
    skip_without_token: bool,

    /// Run continuously as a background daemon ("in //"), taking discovery changes all the time.
    #[arg(long, short = 'c', alias = "continuous")]
    daemon: bool,

    /// Pacing interval in seconds for continuous daemon sync checks.
    #[arg(long, default_value_t = 10)]
    interval: u64,

    /// Read the SITE MODEL instead of the bus: `http://<bim>/api/bim/site.json`
    /// (DATABASE.server.BIM bim/site_json.py, the site IFC as JSON keyed by
    /// GlobalId). Writes devices -> interfaces -> cables -> VLANs -> prefixes
    /// (src/model.rs), get-or-create, nothing deleted.
    #[arg(long, value_name = "URL")]
    from_model: Option<String>,
}

fn main() {
    let mut cli = Cli::parse();
    let (host, port) = apk_plugin_runner::broker_address();
    cli.broker.get_or_insert(host);
    cli.broker_port.get_or_insert(port);

    let read_token = api::token_from_environment();
    let write_token = std::env::var(api::WRITE_TOKEN_ENV).unwrap_or_default();
    // Checked BEFORE a single record is read, because the alternative is
    // draining the whole bus and then failing on the first write — a minute of
    // work to learn something knowable at once.
    if !cli.dry_run && write_token.trim().is_empty() {
        if cli.skip_without_token {
            eprintln!(
                "⏭️  [NETBOX-SYNC] no {} on this node: nothing written. \
                 Export it and run this container again to sync.",
                api::WRITE_TOKEN_ENV
            );
            let skipped = serde_json::json!({
                "netbox": cli.netbox,
                "skipped": format!("no {}", api::WRITE_TOKEN_ENV),
            });
            println!("{}", serde_json::to_string_pretty(&skipped).unwrap_or_default());
            return;
        }
        fail(&format!(
            "no write token. Export {} — the read key cannot create devices \
             (NetBox answers 403), or pass --dry-run to rehearse.",
            api::WRITE_TOKEN_ENV
        ));
    }

    let writer = Writer::new(&cli.netbox, &read_token, write_token.trim(), &cli.site, cli.dry_run);

    // Prove NetBox is there before subscribing. A sync that collects thirty-five
    // records and then discovers the stack is down has wasted the operator's
    // time and told them nothing they could not have been told immediately.
    if let Err(err) = api::Client::new(&cli.netbox, &read_token).alive() {
        fail(&format!("{}: {}", cli.netbox, err.why()));
    }

    eprintln!(
        "🔎 [NETBOX-SYNC] {}:{} {} + {} -> {} site {:?}{}",
        broker_host(&cli),
        broker_port(&cli),
        PRESENCE_WILDCARD,
        IDENTITY_WILDCARD,
        cli.netbox,
        cli.site,
        if cli.dry_run { "  (DRY RUN — nothing will be written)" } else { "" }
    );

    if let Some(url) = cli.from_model.clone() {
        run_from_model(&cli, &writer, &url);
        return;
    }

    if cli.daemon {
        run_daemon(&cli, &writer);
        return;
    }

    let mut harvest = drain(&cli);
    let skip = skipped(&cli);
    let dropped = without_skipped(&mut harvest, &skip);
    eprintln!("⏭️  [NETBOX-SYNC] not written, by sync_skip_protocols {skip:?}: {dropped} device(s)");
    let records = &harvest.devices;
    // ONE LINE FOR WHAT WAS LEFT OUT, not one per document. A bare link or an
    // unlinked presence is the bus being partial, not an error in this run.
    eprintln!(
        "🔗 [NETBOX-SYNC] {} identified, {} linked without identity, {} presence without a link",
        records.len(),
        harvest.unidentified,
        harvest.unlinked,
    );
    if records.is_empty() {
        apk_plugin_runner::elog!(
            warn,
            "⚠️  [NETBOX-SYNC] no identified devices on {}:{}. Is a hunter running?",
            broker_host(&cli),
            broker_port(&cli)
        );
    }

    let mut wrote: Vec<Wrote> = Vec::new();
    for (device_id, found) in records {
        let one = writer.write_device(found);
        match one.outcome {
            Outcome::Refused => apk_plugin_runner::elog!(error, "❌ [NETBOX-SYNC] {device_id}: {}", one.why.clone().unwrap_or_default()),
            Outcome::Created => eprintln!("✅ [NETBOX-SYNC] {device_id}: created"),
            Outcome::Updated => eprintln!("✏️  [NETBOX-SYNC] {device_id}: updated"),
            Outcome::Unchanged => {}
        }
        wrote.push(one);
    }

    let tally = |want: Outcome| wrote.iter().filter(|w| w.outcome == want).count();
    let summary = serde_json::json!({
        "netbox": cli.netbox,
        "site": cli.site,
        "dryRun": cli.dry_run,
        "discovered": records.len(),
        "unidentified": harvest.unidentified,
        "unlinked": harvest.unlinked,
        "created": tally(Outcome::Created),
        "updated": tally(Outcome::Updated),
        "unchanged": tally(Outcome::Unchanged),
        "refused": tally(Outcome::Refused),
        "devices": wrote.iter().map(Wrote::to_json).collect::<Vec<_>>(),
    });
    println!("{}", serde_json::to_string_pretty(&summary).unwrap_or_default());

    // A refusal is a record that did NOT become a device, so the run did not do
    // what it was asked. Exit 2 rather than 0, so a script notices.
    if tally(Outcome::Refused) > 0 {
        std::process::exit(2);
    }
}

/// `--from-model`: the site model (GET /api/bim/site.json) into NetBox, once.
fn run_from_model(cli: &Cli, writer: &Writer, url: &str) {
    let doc: serde_json::Value = match ureq::get(url).call() {
        Ok(res) => match res.into_json() {
            Ok(doc) => doc,
            Err(err) => fail(&format!("{url}: not JSON ({err})")),
        },
        Err(err) => fail(&format!("{url}: {err}")),
    };
    let site = match apkaudio_netbox::model::parse(&doc) {
        Ok(site) => site,
        Err(why) => fail(&format!("{url}: {why}")),
    };
    eprintln!(
        "🏗  [NETBOX-SYNC] site model {url}: {} devices, {} cables, {} VLANs, {} prefixes -> {} site {:?}{}",
        site.devices.len(),
        site.cables.len(),
        site.vlans.len(),
        site.prefixes.len(),
        cli.netbox,
        cli.site,
        if cli.dry_run { "  (DRY RUN — nothing will be written)" } else { "" }
    );
    let run = apkaudio_netbox::model::write(writer, &site);
    let mut summary = run.to_json();
    summary["netbox"] = serde_json::json!(cli.netbox);
    summary["site"] = serde_json::json!(cli.site);
    summary["model"] = serde_json::json!(url);
    summary["dryRun"] = serde_json::json!(cli.dry_run);
    summary["refused"] = serde_json::json!(run.refused());
    println!("{}", serde_json::to_string_pretty(&summary).unwrap_or_default());
    if run.refused() > 0 {
        std::process::exit(2);
    }
}

/// The protocols this run never writes: `--skip-protocol`, else config.ini.
fn skipped(cli: &Cli) -> Vec<String> {
    if cli.skip_protocol.is_empty() {
        apkaudio_netbox::settings::sync_skip_protocols()
    } else {
        cli.skip_protocol.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
    }
}

/// Drop the skipped protocols from a harvest; returns how many went.
fn without_skipped(harvest: &mut Harvest, skip: &[String]) -> usize {
    let before = harvest.devices.len();
    harvest.devices.retain(|_, found| !skip.iter().any(|p| *p == found.protocol));
    before - harvest.devices.len()
}

/// How often the daemon writes every device again, changed or not.
const FULL_RESYNC: Duration = Duration::from_secs(600);

/// One daemon pass: write every identified device and say what happened —
/// refusals by name, and one tally line, the same words the one-shot run uses.
/// A pass that refused everything must not look like a quiet success.
///
/// Only devices whose discovered record differs from what the last pass
/// wrote are written: the bus never goes quiet (readings tick under
/// `Device/#`), and re-writing 285 devices every interval is several hundred
/// NetBox requests for nothing. `written` is cleared by the caller on the full
/// resync, which is what retries refusals and heals drift made in NetBox.
fn daemon_pass(writer: &Writer, harvest: &Harvest, written: &mut BTreeMap<String, Found>, why: &str) {
    let (mut created, mut updated, mut unchanged, mut refused) = (0, 0, 0, 0);
    let mut skipped = 0;
    for (device_id, found) in &harvest.devices {
        if written.get(device_id) == Some(found) {
            skipped += 1;
            continue;
        }
        written.insert(device_id.clone(), found.clone());
        let one = writer.write_device(found);
        match one.outcome {
            Outcome::Refused => {
                refused += 1;
                apk_plugin_runner::elog!(error, "❌ [NETBOX-SYNC] {device_id}: {}", one.why.clone().unwrap_or_default());
            }
            Outcome::Created => {
                created += 1;
                eprintln!("✅ [NETBOX-SYNC] {device_id}: created");
            }
            Outcome::Updated => {
                updated += 1;
                eprintln!("✏️  [NETBOX-SYNC] {device_id}: updated");
            }
            Outcome::Unchanged => unchanged += 1,
        }
    }
    eprintln!(
        "🔗 [NETBOX-SYNC] {why} pass: {} identified · {skipped} same as last pass · {created} created · {updated} updated · {unchanged} unchanged · {refused} refused",
        harvest.devices.len()
    );
}

/// Run continuously in the background, taking discovery changes and syncing all the time.
fn run_daemon(cli: &Cli, writer: &Writer) {
    eprintln!(
        "🔄 [NETBOX-SYNC] Running continuously in daemon mode. Syncing to NetBox site {:?}...",
        cli.site
    );
    let (client, mut connection) = apk_plugin_runner::session::Session::new("netbox", "sync-daemon")
        .to(broker_host(cli), broker_port(cli))
        .capacity(128)
        // The identity tree carries netbox-agent's own `devices` leaf (~12 KB+),
        // over rumqttc's ~10 KB default: the session dropped mid-replay.
        .max_packet(1 << 20)
        .connect();
    // The daemon's own voice on the report contract (ROAD-3731): its elog!
    // lines also go out as LogLines on System/Log/netbox-sync/{level}.
    apk_plugin_runner::report::install(&client, "netbox-sync");

    for (filter, qos) in [(PRESENCE_WILDCARD, QoS::AtLeastOnce), (IDENTITY_WILDCARD, QoS::AtMostOnce)] {
        if let Err(err) = client.subscribe(filter, qos) {
            fail(&format!("cannot subscribe to {filter}: {err}"));
        }
    }

    let mut joined = Discovered::new();
    let settle = Duration::from_secs(cli.settle.max(1));
    let deadline = Duration::from_secs(cli.deadline.max(1));
    let mut last_sync = Instant::now();
    let mut pending_changes = false;

    // A reconnected session has no subscriptions; renew them on every ConnAck
    // after the first (`try_`: this thread is the one draining the queue).
    // Without it the daemon went deaf after one dropped connection.
    let mut connected_before = false;
    let mut on_connack = |client: &rumqttc::Client| {
        if connected_before {
            for (filter, qos) in [(PRESENCE_WILDCARD, QoS::AtLeastOnce), (IDENTITY_WILDCARD, QoS::AtMostOnce)] {
                if let Err(err) = client.try_subscribe(filter, qos) {
                    apk_plugin_runner::elog!(warn, "⚠️  [NETBOX-SYNC] cannot resubscribe {filter}: {err}");
                }
            }
            eprintln!("🔁 [NETBOX-SYNC] reconnected — subscriptions renewed");
        }
        connected_before = true;
    };

    // Initial drain
    let started = Instant::now();
    loop {
        let received = connection.recv_timeout(settle);
        match received {
            Ok(Ok(Event::Incoming(Packet::Publish(publish)))) => {
                joined.ingest(&publish.topic, &publish.payload);
            }
            Ok(Ok(Event::Incoming(Packet::ConnAck(_)))) => on_connack(&client),
            Ok(Ok(_)) => {}
            Ok(Err(_)) | Err(_) => {
                if started.elapsed() >= settle || started.elapsed() >= deadline {
                    break;
                }
            }
        }
    }

    // Initial write
    let skip = skipped(cli);
    let mut initial_harvest = joined.harvest(cli.protocol.as_deref());
    let dropped = without_skipped(&mut initial_harvest, &skip);
    eprintln!("⏭️  [NETBOX-SYNC] not written, by sync_skip_protocols {skip:?}: {dropped} device(s)");
    let mut written: BTreeMap<String, Found> = BTreeMap::new();
    daemon_pass(writer, &initial_harvest, &mut written, "initial");
    let mut last_full = Instant::now();

    // Continuous watch loop
    loop {
        match connection.recv_timeout(Duration::from_secs(1)) {
            Ok(Ok(Event::Incoming(Packet::Publish(publish)))) => {
                joined.ingest(&publish.topic, &publish.payload);
                pending_changes = true;
            }
            Ok(Ok(Event::Incoming(Packet::ConnAck(_)))) => on_connack(&client),
            Ok(Ok(_)) => {}
            Ok(Err(e)) => {
                apk_plugin_runner::elog!(warn, "⚠️  [NETBOX-SYNC] bus: {e}");
                std::thread::sleep(Duration::from_secs(1));
            }
            Err(_) => {}
        }

        if pending_changes && last_sync.elapsed() >= Duration::from_secs(cli.interval.max(1)) {
            let mut harvest = joined.harvest(cli.protocol.as_deref());
            without_skipped(&mut harvest, &skip);
            // Every ten minutes, everything again: refusals retried, and an edit
            // someone made in NetBox that the bus disagrees with is put back.
            let why = if last_full.elapsed() >= FULL_RESYNC {
                written.clear();
                last_full = Instant::now();
                "full resync"
            } else {
                "change"
            };
            daemon_pass(writer, &harvest, &mut written, why);
            pending_changes = false;
            last_sync = Instant::now();
        }
    }
}

/// Every retained presence document and identity topic, joined.
///
/// The join keys on the presence id in a `BTreeMap`, so the write order is
/// stable across runs — a diff of two `netbox-sync` outputs should show what
/// changed on the bench, not what order a hasher happened to pick.
///
/// THE IDENTITY SUBTREE IS SUBSCRIBED AT QoS 0, and that is measured. It
/// replays ~2,200 retained topics on this bench; at QoS 1 mosquitto queues each
/// one and drops what passes `max_queued_messages` (1000 by default), which on
/// 2026-09-27 cost the NMOS bridge the Dante and PlayStation leaves. A QoS 0
/// replay is written straight to the socket.
fn drain(cli: &Cli) -> Harvest {
    // The same constructor `netbox-agent` uses (2026-10-30 audit, NETBOX #4):
    // unique id, bench credentials, keep-alive. The connection is read here by
    // a timed receive, not `paced`, because the drain must end on `settle`.
    let (client, mut connection) = apk_plugin_runner::session::Session::new("netbox", "sync")
        .to(broker_host(cli), broker_port(cli))
        .capacity(64)
        // The identity tree carries netbox-agent's own `devices` leaf (~12 KB+),
        // over rumqttc's ~10 KB default: the session dropped mid-replay.
        .max_packet(1 << 20)
        .connect();
    for (filter, qos) in [(PRESENCE_WILDCARD, QoS::AtLeastOnce), (IDENTITY_WILDCARD, QoS::AtMostOnce)] {
        if let Err(err) = client.subscribe(filter, qos) {
            fail(&format!("cannot subscribe to {filter}: {err}"));
        }
    }

    let mut joined = Discovered::new();
    let mut retained = 0usize;
    let started = Instant::now();
    let mut last_retained = Instant::now();
    let mut seen_retained = std::collections::HashSet::<String>::new();
    let settle = Duration::from_secs(cli.settle.max(1));
    let deadline = Duration::from_secs(cli.deadline.max(1));
    // Broker failures are PACED by the contract's backoff (RP-08): a refusal
    // waits seconds, not the 250 ms this loop used to spin on, and the line is
    // repeated only when the backoff says so or the reason changes.
    let mut backoff = apkaudio_contracts::broker_backoff::Backoff::new();
    let mut last_reason: Option<String> = None;

    loop {
        // A timed receive rather than `iter()`: a bus that goes completely
        // silent after the burst must still end the drain on `settle`.
        let received = connection.recv_timeout(settle);
        if matches!(received, Ok(Ok(_))) {
            backoff.on_success();
        }
        match received {
            Ok(Ok(Event::Incoming(Packet::Publish(publish)))) => {
                if publish.retain {
                    retained += 1;
                    last_retained = Instant::now();
                    seen_retained.insert(publish.topic.clone());
                    joined.ingest(&publish.topic, &publish.payload);
                } else if seen_retained.contains(&publish.topic) {
                    // A live message still folds in where it UPDATES a retained
                    // leaf — it is newer than the retained copy. A topic that is
                    // only ever live (dnssd retains nothing, and restates its
                    // `address` every 30–120 s) is left out: whether it landed in
                    // this drain's window is timing, and a field that comes and
                    // goes with timing PATCHed the device on every run
                    // (measured 2026-10-25, dnssd:APK-Shop.local, run after run).
                    joined.ingest(&publish.topic, &publish.payload);
                }
            }
            Ok(Ok(_)) => {}
            Ok(Err(err)) => {
                let refused = matches!(err, rumqttc::ConnectionError::ConnectionRefused(_));
                let retry = backoff.on_failure(refused);
                let reason = err.to_string();
                if retry.is_news(&reason, &mut last_reason) {
                    match &retry.message {
                        Some(message) => eprintln!("🔒 [NETBOX-SYNC] {message}"),
                        None => apk_plugin_runner::elog!(warn, "⚠️  [NETBOX-SYNC] broker: {reason}{}", retry.suppressed_note()),
                    }
                }
                // Never sleep past the deadline: this is a one-shot.
                std::thread::sleep(retry.wait.min(deadline.saturating_sub(started.elapsed())));
            }
            Err(_) => {}
        }

        // The burst has ended, or we have waited long enough. Checked after
        // every event and every timeout, so a quiet bus exits promptly.
        if retained > 0 && last_retained.elapsed() >= settle {
            break;
        }
        if started.elapsed() >= deadline {
            apk_plugin_runner::elog!(warn, "⚠️  [NETBOX-SYNC] deadline reached after {retained} retained message(s)");
            break;
        }
    }

    let _ = client.disconnect();
    joined.harvest(cli.protocol.as_deref())
}

/// The broker host `main` resolved (argv, else `MQTT_HOST`).
fn broker_host(cli: &Cli) -> &str {
    cli.broker.as_deref().unwrap_or_default()
}

/// The broker port `main` resolved (argv, else `MQTT_PORT`).
fn broker_port(cli: &Cli) -> u16 {
    cli.broker_port.unwrap_or_default()
}

fn fail(why: &str) -> ! {
    eprintln!("{}", serde_json::json!({ "error": why }));
    std::process::exit(1)
}
