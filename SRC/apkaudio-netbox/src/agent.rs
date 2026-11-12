// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `netbox-agent` — the half of this crate that talks to the DataBus.
//!
//! WHAT THIS OWNS. One long-lived process for one NetBox: a broker connection,
//! a poll interval, and the retained topics under
//! `APK.audio/System/Protocols/netbox/Device/{host}/`. It is the thing that
//! makes the bench's inventory of record readable by a display that does not
//! hold a NetBox session of its own.
//!
//! IT READS AND IT DOES NOT WRITE, and that is enforced by the credential
//! rather than by this file's good intentions. The agent is handed the READ
//! key, which NetBox answers 403 to on any POST — measured on this bench. A
//! daemon polling on a timer must never be able to change the inventory of
//! record: `netbox-sync` is the program that writes, it is a separate binary,
//! and it is the one that reads `NETBOX_API_TOKEN_WRITE`.
//!
//! FOUR TOPICS, OR ONE. `state` needs no credential and is always published;
//! `status`, `inventory` and `devices` need one. So an agent started with no
//! token publishes `state` saying `reachable: true, credentialled: false` and
//! stops there — which is the honest report, and is what `netbox_probe.py`
//! already prints at a terminal for the same situation. Going dark instead
//! would make a healthy stack look like a dead one.
//!
//! A ZERO COUNT IS A COMPLETE READ. A fresh NetBox answers `count: 0` to every
//! collection, and that is an inventory nobody has filled in — not a partial
//! read and not a fault. `dcim.rs`'s header carries the measurement; the
//! consequence here is that `published.len()` is compared against the leaves
//! that were ASKED, never against how many rows came back.
//!
//! THE POLL IS SLOW ON PURPOSE. An inventory of record changes when a person
//! changes it, which is a scale of minutes at the very fastest. Sixty seconds
//! against a Django application that also serves the UI a person may be typing
//! into is already generous; a display wanting five-second data wants
//! `apkaudio-trendnet`, not this.
//!
//! THE EXIT CODE IS ABOUT THE AGENT, NOT ABOUT NETBOX. A NetBox that is down is
//! a fact this process successfully published, so it exits 0 with
//! `reachable: false` on the bus. Only a local failure exits 1.
//!
//! ONE PROCESS, ONE NETBOX, SUPERVISED BY THE RUNNER AND DOCKER. Without
//! `--once`, `main` hands `run` to `apk_plugin_runner::serve`, which owns the
//! broker session, the retained config and the last will, and exits the
//! process when `run` returns or panics; compose (`Docker/docker-compose.yml`,
//! container `Plugin-NETBOX`, profile `vendors`) restarts it. Only `--once`
//! runs bare, from a shell, and stops when it is done.

use apkaudio_contracts::agent_state::{agent_topic, AgentReport, AGENT_LEAF_STATE};
use apkaudio_netbox::{api, dcim, health, publish};
use clap::Parser;
use apk_plugin_runner::session::{paced, Session};
use apkaudio_netbox::settings::Supported;
use rumqttc::{Client, QoS};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Parser)]
#[command(name = "netbox-agent")]
#[command(about = "Publish the bench's NetBox inventory to the DataBus")]
struct Cli {
    /// The NetBox base URL. Default: `$NETBOX_URL`, else `config.ini [netbox] base_url`.
    #[arg(long, default_value_t = apkaudio_netbox::settings::base_url())]
    netbox: String,

    /// Broker host for `--once`. Defaults to the runner's own answer
    /// (`apk_plugin_runner::broker_address()`, i.e. `MQTT_HOST`), so a bare
    /// run dials the same broker the supervised agent does.
    #[arg(long)]
    broker: Option<String>,

    /// Broker port for `--once`; defaults to `MQTT_PORT` the same way.
    #[arg(long)]
    broker_port: Option<u16>,

    /// Seconds between polls. See the header for why sixty and not five.
    #[arg(long, default_value_t = 60)]
    interval: u64,

    /// Device rows per published page.
    #[arg(long, default_value_t = dcim::DEFAULT_PAGE)]
    limit: usize,

    /// Poll once and exit. What a smoke test and a measurement harness want;
    /// the loop is what a bench wants.
    #[arg(long)]
    once: bool,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// ON THE PLUGIN RUNNER since PLAN-3316.01 step 7: the runner owns the
/// module-level parts every plugin has — the retained `config`, the
/// `incoming/state` will, the `incoming/api` self-description and the self test
/// (`apkaudio_netbox::self_test`) — the parts the retired orchestrator's
/// `REGISTRY` used to hold for `netbox`. The broker is then the runner's (`MQTT_HOST`/`MQTT_PORT`, as for
/// every plugin); `--broker`/`--broker-port` are read only by `--once`.
/// This agent's own `Agent/state` will below is unchanged.
fn main() {
    // This crate's own name and version into `incoming/api` (PLAN-3407.01).
    apk_plugin_runner::stamp!();
    let cli = Cli::parse();
    if cli.once {
        let (host, port) = apk_plugin_runner::broker_address();
        let broker = cli.broker.clone().unwrap_or(host);
        let port = cli.broker_port.unwrap_or(port);
        run(cli, &broker, port);
        return;
    }
    // The manifest compiled in (ROAD-3472): the runner serves `GET /status` /
    // `GET /telemetry` on 127.0.0.1:8203 — `running` until NetBox first
    // answers, `serving` after.
    apk_plugin_runner::__declare_manifest!("agent.toml");
    apk_plugin_runner::serve(
        apk_plugin_runner::Plugin {
            token: "netbox",
            config_ini: apkaudio_netbox::settings::CONFIG_INI,
            self_test: apkaudio_netbox::self_test::self_test_json,
        },
        vec![("netbox-agent", Box::new(move |host: String, port: u16| run(cli, &host, port)))],
    )
}

fn run(cli: Cli, broker: &str, broker_port: u16) {
    // The READ key only. See the header: this binary must not be able to write.
    let client = api::Client::new(&cli.netbox, &api::token_from_environment());

    // ONE CONSTRUCTOR (2026-10-30 audit, NETBOX #4): the runner's `Session`
    // gives the unique client id (`apk-netbox-agent-<node>-<pid>-<nonce>`, so a
    // second NetBox agent never kicks this one off the broker), the bench
    // credentials and the keep-alive; `netbox-sync` builds its session the same
    // way. The will is the agent's own state and not NetBox's: if this process
    // dies, what stops being true is that anybody is asking. The last known
    // inventory stays retained on purpose.
    // THE PACKET CEILING (2026-11-05): rumqttc refuses an outgoing packet
    // over ~10 KB, and it refuses it in the event loop, after `publish()` has
    // already said ok. The `devices` leaf for 138 devices is ~38 KB, so the
    // agent reported it published and the broker never saw it. 1 MiB holds a
    // full page (dcim::DEFAULT_PAGE) with room; mosquitto's own limit is far
    // above it.
    let mut session = Session::new(publish::PROTO, "agent").to(broker, broker_port).capacity(32).max_packet(MAX_PACKET);
    if let Ok(topic) = agent_topic(publish::PROTO, AGENT_LEAF_STATE) {
        session = session.last_will(topic, "unavailable");
    }
    let label = session.label();
    let (bus, mut connection) = session.connect();
    // THE ORPHAN SWEEP (LOOSE-plugin-netbox-a-retained-…-8081state). Every
    // leaf is retained and the host is in the topic, so a NetBox this agent
    // used to poll stays on the broker for ever unless somebody clears it.
    // Each tick re-subscribes to `Device/+/state`, which replays the retained
    // rows; a foreign one older than `publish::STALE_AFTER_MS` has all its
    // leaves cleared (empty retained). `try_publish`, because this closure runs
    // on the thread that drains the request channel.
    let sweeper = bus.clone();
    let own = cli.netbox.clone();
    std::thread::spawn(move || {
        for event in paced(&label, &mut connection) {
            let rumqttc::Event::Incoming(rumqttc::Packet::Publish(p)) = event else { continue };
            if !p.retain {
                continue;
            }
            for topic in publish::orphan_leaves(&p.topic, &p.payload, &own, now_ms()) {
                eprintln!("🧹 [NETBOX] clearing orphaned retained {topic}");
                apk_plugin_runner::loopback::published(sweeper.try_publish(topic, QoS::AtLeastOnce, true, Vec::<u8>::new()).is_ok());
            }
        }
    });

    eprintln!(
        "🔀 [NETBOX] {} -> {}:{} {}{}",
        cli.netbox,
        broker,
        broker_port,
        apkaudio_contracts::broker_auth::describe(),
        if client.has_token() { "" } else { " (no token — state only)" }
    );

    // THE HEALTHCHECK READS THIS (`netbox-cli health`, LOOSE-plugin-netbox-
    // pluginnetbox-reads-up): one record per poll of whether NetBox answered,
    // stale after three missed polls. A steady state is logged once (`said`).
    let stale_after = cli.interval.max(1) * 3;
    let mut said = health::Said::default();
    loop {
        // STALL DETECTION (RP-09): one tick per poll pass arms the runner's
        // per-agent clock, so a poll wedged in NetBox's HTTP stack for longer
        // than APK_PLUGIN_STALL_SECS exits 75 and compose restarts it.
        apk_plugin_runner::tick();
        let _ = bus.subscribe(publish::state_wildcard(), QoS::AtMostOnce);
        let answered = poll_once(&bus, &client, cli.limit, &mut said);
        said.end_poll();
        health::record(now_ms() as u64 / 1000, stale_after, answered.as_ref().map(|_| ()).map_err(String::as_str));
        if cli.once {
            break;
        }
        idle(Duration::from_secs(cli.interval.max(1)));
    }

    // `Agent/state` ends this run at `unavailable`, and that is the LAST WILL
    // firing rather than a clean goodbye — the same measured behaviour
    // `netgear-agent` and `trendnet-agent` record. It is the honest answer for
    // both shapes: after a `--once` run nobody is asking NetBox anything, and
    // after a killed daemon nobody is either.
    let _ = bus.disconnect();
    std::thread::sleep(Duration::from_millis(500));
}

/// The wait between polls, ticking as it goes. An `--interval` longer than the
/// runner's stall window is a slow poll, not a stalled agent, so the idle
/// stretch keeps the clock moving in slices; only the poll itself can stall.
fn idle(total: Duration) {
    const SLICE: Duration = Duration::from_secs(30);
    let mut left = total;
    while !left.is_zero() {
        let nap = left.min(SLICE);
        std::thread::sleep(nap);
        left -= nap;
        apk_plugin_runner::tick();
    }
}

/// One tick: the credential-free question, then the three that need a token.
///
/// A READ THAT FAILS DOES NOT ABORT THE TICK. A token scoped to DCIM and not
/// IPAM is a real configuration, not a dead NetBox, and dropping the good
/// leaves because of a bad one is how a display goes blank for a reason nobody
/// can see. The failures land in `state`.
///
/// `Err(why)` when NetBox did not answer at all — what the healthcheck fails on.
/// The MQTT packet ceiling, both directions. See the session above.
const MAX_PACKET: usize = 1 << 20;

fn poll_once(bus: &Client, client: &api::Client, limit: usize, said: &mut health::Said) -> Result<(), String> {
    let at = now_ms();
    let host = client.base();

    // 1. Is anything there at all. No credential, so this is the one answer
    //    that is always available.
    if let Err(err) = client.alive() {
        said.say(format!("❌ [NETBOX] {host}: {}", err.why()));
        send(bus, host, "state", publish::unreachable(host, at, err.why(), err.is_credential()));
        report(bus, host, 0, 0, false);
        return Err(err.why().to_string());
    }

    // 2. A run with no token stops here, honestly, rather than going dark.
    if !client.has_token() {
        said.say(format!("↩️  [NETBOX] {host}: up, but no token — nothing can be said about the inventory"));
        send(bus, host, "state", publish::reachable(host, at, &[], false));
        report(bus, host, 0, 0, true);
        return Ok(());
    }

    // 3. What it is holding.
    type Read = fn(&api::Client) -> Result<Value, api::Error>;
    let asked: [(&str, Read); 2] = [("status", dcim::status), ("inventory", dcim::inventory)];

    let mut published: Vec<&str> = Vec::new();
    let mut first_failure: Option<String> = None;
    let mut version_note: Option<String> = None;
    for (leaf, read) in asked {
        match read(client) {
            Ok(mut body) => {
                if leaf == "status" {
                    version_note = judge_version(&mut body, said);
                }
                send(bus, host, leaf, publish::envelope(host, leaf, at, body));
                published.push(leaf);
            }
            Err(err) => {
                said.say(format!("⚠️  [NETBOX] {host} {leaf}: {}", err.why()));
                first_failure.get_or_insert(format!("{leaf}: {}", err.why()));
            }
        }
    }

    // `devices` takes the page size, so it is asked separately rather than
    // bent into the table above with an ignored argument.
    match dcim::devices(client, limit) {
        Ok(body) => {
            send(bus, host, "devices", publish::envelope(host, "devices", at, body));
            published.push("devices");
        }
        Err(err) => {
            said.say(format!("⚠️  [NETBOX] {host} devices: {}", err.why()));
            first_failure.get_or_insert(format!("devices: {}", err.why()));
        }
    }

    match dcim::device_index(client) {
        Ok(body) => {
            send(bus, host, "index", publish::envelope(host, "index", at, body));
            published.push("index");
        }
        Err(err) => {
            said.say(format!("⚠️  [NETBOX] {host} index: {}", err.why()));
            first_failure.get_or_insert(format!("index: {}", err.why()));
        }
    }

    let wanted = publish::CREDENTIALLED_LEAVES.len();
    if published.is_empty() {
        // It answered `/login/` and refused everything else. That is a
        // credential problem — the token is the only thing that changed
        // between the two — and saying so is what stops somebody restarting a
        // healthy stack.
        let why = first_failure.unwrap_or_else(|| "no leaf could be read".to_string());
        send(bus, host, "state", publish::unreachable(host, at, &why, true));
    } else {
        send(bus, host, "state", publish::reachable(host, at, &published, true));
    }
    report_with(bus, host, published.len(), wanted, true, version_note.as_deref());
    Ok(())
}

/// THE SUPPORTED-VERSION CHECK (2026-10-30 audit, NETBOX #3). `dcim.rs`'s
/// field table was measured against NetBox 4.x; a NetBox outside
/// `config.ini [netbox] supported_min..supported_below` may have renamed what
/// that table reads. The verdict is written into the `status` leaf
/// (`supported`, `supportedRange`) and returned as the note `Agent/state`
/// carries — `Some` only when the version is outside the range or unreadable,
/// which also turns the agent's state to `partial`.
fn judge_version(status: &mut Value, said: &mut health::Said) -> Option<String> {
    let version = status["netboxVersion"].as_str().unwrap_or_default().to_string();
    let Some(range) = Supported::configured() else {
        return Some("config.ini declares no supported NetBox range".to_string());
    };
    let verdict = range.admits(&version);
    status["supported"] = verdict.map(Value::Bool).unwrap_or(Value::Null);
    status["supportedRange"] = Value::String(range.describe());
    match verdict {
        Some(true) => None,
        Some(false) => {
            let note = format!("NetBox {version} is outside the supported range {}", range.describe());
            said.say(format!("⚠️  [NETBOX] {note}"));
            Some(note)
        }
        None => {
            let note = format!("NetBox reported no readable version ({version:?}); supported {}", range.describe());
            said.say(format!("⚠️  [NETBOX] {note}"));
            Some(note)
        }
    }
}

/// The agent's own account of itself, on the same leaves every other hunter
/// uses, so `System/Protocols/+/Agent/+` sees this one too.
///
/// A TOKENLESS RUN IS `partial`, NOT `unavailable`. The stack is up and this
/// process is doing everything it was given the means to do; calling that
/// unavailable would put a fault on a container that is working. `wanted: 0`
/// is how that case reaches here.
fn report(bus: &Client, host: &str, got: usize, wanted: usize, alive: bool) {
    report_with(bus, host, got, wanted, alive, None)
}

/// [`report`], with the version verdict: an unsupported NetBox is `partial`
/// and says why in the detail.
fn report_with(bus: &Client, host: &str, got: usize, wanted: usize, alive: bool, version_note: Option<&str>) {
    let mut detail = format!("{host}: {got} of {wanted} credentialled leaves");
    if let Some(note) = version_note {
        detail.push_str("; ");
        detail.push_str(note);
    }
    let state = if !alive {
        AgentReport::unavailable(publish::PROTO, &detail)
    } else if wanted == 0 || got < wanted || version_note.is_some() {
        AgentReport::partial(publish::PROTO, &detail)
    } else {
        AgentReport::listening(publish::PROTO, &detail)
    };
    if let Ok(state) = state
        && let Ok(publications) = state.on([host]).publications()
    {
        for (topic, payload, retain) in publications {
            apk_plugin_runner::loopback::published(bus.publish(topic, QoS::AtLeastOnce, retain, payload).is_ok());
        }
    }
}

/// Retained, always — see `publish.rs`'s header for why. A topic that cannot be
/// built is a programming error rather than a NetBox problem, so it is said out
/// loud instead of dropped.
fn send(bus: &Client, host: &str, leaf: &str, payload: Value) {
    match publish::device_topic(host, leaf) {
        Ok(topic) => {
            apk_plugin_runner::loopback::published(bus.publish(topic, QoS::AtLeastOnce, true, payload.to_string()).is_ok());
        }
        Err(e) => apk_plugin_runner::elog!(error, "❌ [NETBOX] cannot address {host}/{leaf}: {e}"),
    }
}
