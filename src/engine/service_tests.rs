//! End-to-end Windows checks. A private protocol-v1 named pipe stands in for
//! canserver. No adapter or external process is involved.
use super::{Engine, Id};
use crate::{
    can_io::Command, dbc_filter::Selection, recording::reader::Capture, timestamps::Epoch,
    transmit::Transmit,
};
use crosscan::{
    can::CanFrame,
    protocol::{self, *},
};
use std::{
    sync::{Arc, Mutex, atomic::AtomicBool},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

const TIMEOUT: Duration = Duration::from_secs(5);

fn wait_for(engine: &mut Engine, done: impl Fn(&Engine) -> bool) {
    let start = Instant::now();
    loop {
        engine.tick();
        assert!(engine.errors.is_empty(), "{:?}", engine.errors);
        if done(engine) {
            return;
        }
        assert!(
            start.elapsed() < TIMEOUT,
            "Timed out waiting for the CAN engine"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

async fn respond(pipe: &mut NamedPipeServer, id: u64, reply: Reply) {
    write_message(
        pipe,
        &ServerMessage {
            version: VERSION,
            body: ServerBody::Reply { id, reply },
        },
    )
    .await
    .unwrap();
}

fn mock_status(name: &str, driver: &str, capability: Option<bool>, enabled: bool) -> Status {
    Status {
        name: name.into(),
        driver: driver.into(),
        device: "cydervis-test".into(),
        bitrate: 500_000,
        desired_up: true,
        state: InterfaceState::Up,
        bus_state: BusState::ErrorActive,
        timestamps: enabled,
        capabilities: Capabilities {
            hardware_timestamps: capability,
            ..Default::default()
        },
        counters: Counters::default(),
        active_clients: 1,
        last_error: None,
        last_rx_timestamp_us: None,
        hardware_rx_error_counter: None,
        hardware_tx_error_counter: None,
    }
}

fn connect(
    engine: &mut Engine,
    name: &str,
    driver: &str,
    capability: Option<bool>,
    enabled: bool,
) -> NamedPipeServer {
    let status = mock_status(name, driver, capability, enabled);
    let mut pipe = {
        let _guard = engine.runtime().enter();
        // Windows can keep a closed instance alive until the pending async
        // read completes. Still require exclusive ownership on replacement.
        let path = pipe_name(name).unwrap();
        let start = Instant::now();
        loop {
            match ServerOptions::new().first_pipe_instance(true).create(&path) {
                Ok(server) => break server,
                Err(e)
                    if engine.generation > 0
                        && e.raw_os_error() == Some(5)
                        && start.elapsed() < TIMEOUT =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => panic!("Cannot create private test pipe {path}: {e}"),
            }
        }
    };
    engine.connect(name).unwrap();
    engine.runtime().block_on(async {
        tokio::time::timeout(TIMEOUT, async {
            pipe.connect().await.unwrap();
            for _ in 0..2 {
                let request: Request = read_message(&mut pipe).await.unwrap();
                assert_eq!(request.version, VERSION);
                let reply = match request.command {
                    protocol::Command::Hello { subscription } => {
                        assert!(subscription.receive);
                        assert!(!subscription.receive_own_messages);
                        assert_eq!(subscription.error_mask, 0x1fff_ffff);
                        Reply::Hello {
                            client_id: 1,
                            status: status.clone(),
                        }
                    }
                    protocol::Command::Status => Reply::Status {
                        status: status.clone(),
                    },
                    _ => panic!("Unexpected command during connection"),
                };
                respond(&mut pipe, request.id, reply).await;
            }
        })
        .await
        .unwrap();
    });
    wait_for(engine, |e| e.bitrate == status.bitrate);
    pipe
}

fn deliver(
    engine: &Engine,
    pipe: &mut NamedPipeServer,
    seq: u64,
    frame: CanFrame,
    host_us: u64,
    hardware: Option<u64>,
) {
    let message = ServerMessage {
        version: VERSION,
        body: ServerBody::Frame {
            event: FrameEvent {
                sequence: seq,
                frame: Frame::from(&frame),
                direction: Direction::Rx,
                source_client_id: None,
                timestamp_us: 1_710_000_000_000_000 + host_us,
                hardware_timestamp_us: hardware,
            },
        },
    };
    engine
        .runtime()
        .block_on(write_message(pipe, &message))
        .unwrap();
}

fn timestamp_case(driver: &str, capability: Option<bool>, enabled: bool, epoch: Epoch) {
    let mut engine = Engine::new().unwrap();
    engine.set_epoch(epoch);
    engine.load_dbc(Some("tests/transmit.dbc".into())).unwrap();
    let name = format!("cyder_clock_{}", std::process::id());
    let mut pipe = connect(&mut engine, &name, driver, capability, enabled);
    let status = |code| {
        if !matches!(driver, "gsusb" | "pcan") || capability != Some(true) {
            0
        } else if enabled {
            code
        } else {
            1
        }
    };
    assert_eq!(engine.hardware, status(2));
    let folder = tempfile::tempdir().unwrap();
    let start = engine.start.elapsed().as_micros() as u64;
    let paths = engine.start_recording(folder.path(), 2, "mf4").unwrap();
    assert_eq!(paths.len(), 2);
    engine.set_epoch(if epoch == Epoch::Application {
        Epoch::System
    } else {
        Epoch::Application
    });
    assert!(engine.timeline.epoch == epoch);

    // Deliberate delivery jitter and one out-of-order hardware sample.
    let hardware = [0, 1000, 2000, 1500, 3000, 4000];
    let host = [0, 80_000, 83_000, 88_000, 138_000, 153_000];
    for (i, us) in hardware.into_iter().enumerate() {
        let frame = CanFrame::new_eff(0x10302, &[0x6f, 0x12, 0x83, 0x3a, 11, 1, 0, 0]).unwrap();
        deliver(
            &engine,
            &mut pipe,
            i as u64 + 1,
            frame,
            host[i],
            enabled.then_some(9_000_000 + us),
        );
    }
    wait_for(&mut engine, |e| e.received == 6);
    assert_eq!(engine.hardware, status(3));
    if enabled {
        assert!((engine.rows[0].hz - 1000.0).abs() < 0.01);
    }
    deliver(
        &engine,
        &mut pipe,
        7,
        CanFrame::new(0x456, &[42]).unwrap(),
        180_000,
        None,
    );
    wait_for(&mut engine, |e| e.received == 7);
    assert_eq!(engine.hardware, status(4));
    let origin = engine.timeline.origin();
    let trace: Vec<_> = engine
        .history
        .iter()
        .map(|frame| crate::format_can_frame(frame, origin))
        .collect();
    assert_eq!(trace.last().unwrap().split_whitespace().nth(1), Some("456"));
    let times: Vec<_> = trace
        .iter()
        .filter(|line| line.split_whitespace().nth(1) == Some("00010302"))
        .map(|line| {
            line.split_whitespace()
                .next()
                .unwrap()
                .parse::<f64>()
                .unwrap()
        })
        .collect();
    assert_eq!(times.len(), 6);
    for (time, us) in times.iter().zip(if enabled { hardware } else { host }) {
        assert!(
            (time - times[0] - us as f64 * 1e-6).abs() < 1e-6,
            "{trace:?}"
        );
    }
    match epoch {
        Epoch::System => assert!(
            (times[0]
                - SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_secs_f64())
            .abs()
                < 5.
        ),
        Epoch::Application => {
            assert!(times[0] >= start as f64 / 1e6 && times[0] < start as f64 / 1e6 + 5.)
        }
        Epoch::Recording => assert!((0.0..5.0).contains(&times[0])),
    }
    engine.stop_recording().unwrap();
    for path in paths {
        let cancelled = AtomicBool::new(false);
        let mut capture = Capture::open(&path, &cancelled).unwrap();
        assert_eq!(capture.info().start_time_ns, origin.epoch_ns.to_string());
        let decoded = path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("-decoded.mf4");
        let page = capture.page(0, 0, 500, &engine.parser, &cancelled).unwrap();
        let rows: Vec<_> = page
            .rows
            .iter()
            .filter(|row| decoded || row[2] == "10302")
            .collect();
        assert_eq!(rows.len(), times.len());
        for (row, time) in rows.iter().zip(&times) {
            assert!(
                (row[0].parse::<f64>().unwrap() - time).abs() < 1e-6,
                "Trace and MF4 timestamps disagree"
            );
        }
    }
    assert!(
        engine
            .start_recording(&folder.path().join("missing"), 0, "csv")
            .is_err()
    );
    assert_eq!(engine.timeline.origin().offset_us, origin.offset_us);
    engine.set_epoch(Epoch::Recording);
    engine.start_recording(folder.path(), 0, "csv").unwrap();
    assert!(
        engine
            .timeline
            .origin()
            .timestamp_us(engine.history[0].timestamp().unwrap())
            < 0
    );
    engine.disconnect();
    assert!(!engine.recording && engine.errors.is_empty());
    assert_eq!(engine.hardware, 0);
}

#[test]
fn provenance_named_pipe_distinguishes_echo_peer_and_failed_write() {
    use crate::provenance::{Change, Event as Kind, Source};
    let mut engine = Engine::new().unwrap();
    let name = format!("cyder_direction_{}", std::process::id());
    let mut pipe = connect(&mut engine, &name, "gsusb", Some(true), true);
    let dir = tempfile::tempdir().unwrap();
    let paths = engine.start_recording(dir.path(), 0, "mf4").unwrap();
    let frame = CanFrame::new(0x123, &[42]).unwrap();
    engine.send(Command::Send(frame.clone())).unwrap();
    let request: Request = engine.runtime().block_on(read_message(&mut pipe)).unwrap();
    wait_for(&mut engine, |e| e.history.len() == 1);
    assert_eq!(engine.history[0].meta.event, Kind::Submitted);
    engine
        .runtime()
        .block_on(respond(&mut pipe, request.id, Reply::Ok));
    wait_for(&mut engine, |e| e.history.len() == 2);
    engine
        .runtime()
        .block_on(write_message(
            &mut pipe,
            &ServerMessage {
                version: VERSION,
                body: ServerBody::Frame {
                    event: FrameEvent {
                        sequence: 1,
                        frame: Frame::from(&frame),
                        direction: Direction::LocalTx,
                        source_client_id: Some(2),
                        timestamp_us: 1_710_000_000_000_000,
                        hardware_timestamp_us: None,
                    },
                },
            },
        ))
        .unwrap();
    for (i, (host, clock)) in [
        (1000, Some(9_000_000)),
        (40_000, Some(9_001_000)),
        (42_000, None),
        (44_000, Some(0)),
    ]
    .into_iter()
    .enumerate()
    {
        deliver(&engine, &mut pipe, i as u64 + 2, frame.clone(), host, clock);
    }
    wait_for(&mut engine, |e| e.received == 4);
    assert_eq!(engine.history.len(), 7);
    assert_eq!(engine.history[3].meta.source, Source::Hardware);
    assert_eq!(
        engine.history[4].timestamp().unwrap() - engine.history[3].timestamp().unwrap(),
        1000
    );
    assert_eq!(engine.history[5].meta.change, Change::Fallback);
    assert_eq!(engine.history[6].meta.change, Change::Reset);
    engine.send(Command::Send(frame)).unwrap();
    let request: Request = engine.runtime().block_on(read_message(&mut pipe)).unwrap();
    engine
        .runtime()
        .block_on(write_message(
            &mut pipe,
            &ServerMessage {
                version: VERSION,
                body: ServerBody::Error {
                    id: request.id,
                    code: "failed".into(),
                    message: "test rejected".into(),
                },
            },
        ))
        .unwrap();
    let start = Instant::now();
    while engine.connected().is_some() {
        engine.tick();
        assert!(start.elapsed() < TIMEOUT);
        std::thread::yield_now();
    }
    assert!(engine.incomplete.is_some());
    let expected = [
        Kind::Submitted,
        Kind::Accepted,
        Kind::Local,
        Kind::Rx,
        Kind::Rx,
        Kind::Rx,
        Kind::Rx,
        Kind::Submitted,
        Kind::Failed,
    ];
    assert_eq!(
        engine
            .history
            .iter()
            .map(|e| e.meta.event)
            .collect::<Vec<_>>(),
        expected
    );
    let mut file = Capture::open(&paths[0], &AtomicBool::new(false)).unwrap();
    for (group, events) in [
        (0, vec![Kind::Submitted, Kind::Submitted, Kind::Failed]),
        (1, expected[1..7].to_vec()),
    ] {
        assert_eq!(file.info().groups[group].records, events.len() as u64);
        for (i, kind) in events.iter().enumerate() {
            let row = file.row(group, i as u64, &engine.parser).unwrap();
            assert_eq!(row.meta.event, *kind);
            assert_eq!(row.interface, name);
            assert_eq!(row.bus, Some(1));
        }
    }
    if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
        assert!(
            std::process::Command::new(python)
                .arg("tests/verify_provenance.py")
                .arg(&paths[0])
                .status()
                .unwrap()
                .success()
        );
    }
}

#[test]
fn trace_and_recordings_follow_hardware_timestamps_and_epoch() {
    for epoch in [Epoch::System, Epoch::Application, Epoch::Recording] {
        timestamp_case("gsusb", Some(true), true, epoch);
    }
    for (driver, capability, enabled) in [
        ("gsusb", Some(false), true),
        ("gsusb", None, true),
        ("slcan", None, true),
        ("virtual", Some(true), true),
        ("gsusb", Some(true), false),
        ("pcan", Some(true), true),
    ] {
        timestamp_case(driver, capability, enabled, Epoch::Application);
    }
}

#[test]
fn active_subscription_reports_bus_off_and_only_its_own_drops() {
    let mut engine = Engine::new().unwrap();
    let name = format!("cyder_health_{}", std::process::id());
    let mut pipe = connect(&mut engine, &name, "virtual", None, false);
    let folder = tempfile::tempdir().unwrap();
    engine.filter_trace("0~0,#40").unwrap();
    engine.recording_scope = super::Scope::FollowFilters;
    let paths = engine.start_recording(folder.path(), 0, "csv").unwrap();
    deliver(
        &engine,
        &mut pipe,
        1,
        CanFrame::new_error(0x40).unwrap(),
        0,
        None,
    );
    wait_for(&mut engine, |e| e.received == 1);
    assert!(
        engine
            .trace_filter
            .matches(engine.history.back().unwrap(), &name)
    );
    let mut status = mock_status(&name, "virtual", None, false);
    status.bus_state = BusState::BusOff;
    status.hardware_tx_error_counter = Some(255);
    status.counters.client_drops = 91;
    let stats = |client_id, dropped| ClientStats {
        client_id,
        queue_capacity: 1024,
        queued: 0,
        delivered: 1,
        dropped,
        filtered: 32,
    };
    engine.runtime().block_on(async {
        for _ in 0..2 {
            let request: Request = tokio::time::timeout(TIMEOUT, read_message(&mut pipe))
                .await
                .unwrap()
                .unwrap();
            let reply = match request.command {
                protocol::Command::Status => Reply::Status {
                    status: status.clone(),
                },
                protocol::Command::Clients => Reply::Clients {
                    clients: vec![stats(9, 90), stats(1, 1)],
                },
                _ => panic!("unexpected request"),
            };
            respond(&mut pipe, request.id, reply).await;
        }
    });
    wait_for(&mut engine, |e| e.health.latest.bus == Some("bus-off"));
    assert!(engine.connected().is_some());
    assert_eq!(engine.health.latest.tx_errors, Some(255));
    assert_eq!(engine.health.latest.rx_errors, None);
    assert_eq!(engine.health.service_lost, 1);
    assert_eq!(engine.health.local_lost, 0);
    assert!(engine.incomplete.is_some());
    engine.disconnect();
    assert!(
        std::fs::read_to_string(&paths[0])
            .unwrap()
            .contains("20000040#")
    );
    drop(pipe);
    let _replacement = connect(&mut engine, &name, "virtual", None, false);
    assert_eq!(engine.health.lost(), 0);
    assert_eq!(engine.health.latest.bus, Some("error-active"));
    engine.disconnect();
}

#[test]
fn normal_shutdown_finalizes_recording_while_paused() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::new().unwrap();
    let name = format!("cyder_shutdown_{}", std::process::id());
    let mut pipe = connect(&mut engine, &name, "virtual", None, false);
    let paths = engine.start_recording(dir.path(), 0, "mf4").unwrap();
    engine.display_paused = true;
    deliver(
        &engine,
        &mut pipe,
        1,
        CanFrame::new(0x456, &[42]).unwrap(),
        1,
        None,
    );
    let start = Instant::now();
    while engine.capture.lock().unwrap().received == 0 {
        assert!(start.elapsed() < TIMEOUT);
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(engine);
    let capture = Capture::open(&paths[0], &AtomicBool::new(false)).unwrap();
    assert_eq!(capture.info().groups[0].records, 1);
    let summary = std::fs::read_to_string(crate::recording::session::log_path(&paths[0])).unwrap();
    assert!(
        summary
            .lines()
            .last()
            .unwrap()
            .contains("\"event\":\"finish\"")
    );
}

#[test]
fn live_filters_affect_the_expected_views_and_csv_is_finalized_on_disconnect() {
    let mut engine = Engine::new().unwrap();
    engine.load_dbc(Some("tests/transmit.dbc".into())).unwrap();
    let name = format!("cyder_filter_{}", std::process::id());
    let mut pipe = connect(&mut engine, &name, "virtual", None, false);
    let known = CanFrame::new_eff(0x10302, &[0x6f, 0x12, 0x83, 0x3a, 11, 1, 0, 0]).unwrap();
    let unknown = CanFrame::new(0x456, &[42]).unwrap();
    engine.set_plotted([Id::of(&known)].into_iter().collect());
    let folder = tempfile::tempdir().unwrap();
    engine.recording_scope = super::Scope::FollowFilters;
    let paths = engine.start_recording(folder.path(), 0, "csv").unwrap();
    engine.filter_trace("456:7FF").unwrap();
    assert!(engine.filter_trace("invalid:mask").is_err());
    deliver(&engine, &mut pipe, 1, known.clone(), 0, None);
    deliver(&engine, &mut pipe, 2, unknown.clone(), 100, None);
    wait_for(&mut engine, |e| e.received == 2);
    // The candump filter only affects the trace and recorder.
    assert_eq!(engine.rows.len(), 2);
    assert_eq!(engine.plot_frames.len(), 1);
    assert!(!engine.trace_filter.matches(&known.clone().into(), &name));

    engine
        .select_messages(Selection {
            messages: Some(["SetComplementaryFilter".to_owned()].into_iter().collect()),
            non_decoded: false,
        })
        .unwrap();
    assert_eq!(engine.rows.len(), 1);
    assert!(engine.history.is_empty());
    engine.filter_trace("").unwrap();
    deliver(&engine, &mut pipe, 3, unknown, 200, None);
    deliver(&engine, &mut pipe, 4, known, 300, None);
    wait_for(&mut engine, |e| {
        e.history.back().is_some_and(|frame| frame.id() == 0x10302) && e.received >= 3
    });
    assert_eq!(engine.received, 3);
    assert_eq!(engine.rows.len(), 1);
    assert_eq!(engine.history.len(), 1);
    assert_eq!(engine.plot_frames.len(), 1);
    engine.disconnect();
    assert!(engine.errors.is_empty());
    let csv = std::fs::read_to_string(&paths[0]).unwrap();
    let lines: Vec<_> = csv.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[1].contains("456#2A"));
    assert!(lines[2].contains("00010302#6F12833A0B010000"));
}

// Drive the same draft fields and Send checkbox that users interact with.
#[derive(Default)]
struct Table {
    tx: Transmit,
    ctx: egui::Context,
    added: u64,
}

impl Table {
    fn draw(&mut self, engine: &mut Engine, events: Vec<egui::Event>) -> egui::FullOutput {
        self.tx.tick(engine);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1120., 540.),
            )),
            events,
            ..Default::default()
        };
        self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| self.tx.controls(ui, engine));
                self.tx.ui(ui, engine);
            });
        })
    }

    fn click(&mut self, engine: &mut Engine, pos: egui::Pos2) {
        self.draw(engine, vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.draw(
                engine,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        assert!(engine.errors.is_empty(), "{:?}", engine.errors);
    }

    fn prepare(&mut self, engine: &mut Engine, id: u32, period: u64) -> egui::Pos2 {
        let label = |output: &egui::FullOutput, name: &str| {
            output
                .shapes
                .iter()
                .rev()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == name => {
                        Some(text.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Transmit table is missing {name}"))
        };
        let frame = self.draw(engine, vec![]);
        self.click(engine, label(&frame, "+ Add new").center());
        self.added += 1;
        self.draw(engine, vec![]);
        for (column, value) in [period.to_string(), format!("{id:X}"), "01 02 03".to_owned()]
            .into_iter()
            .enumerate()
        {
            let field = egui::Id::new(("tx", self.added, column));
            self.ctx.memory_mut(|mem| mem.request_focus(field));
            self.draw(engine, vec![]);
            self.draw(engine, vec![egui::Event::Text(value)]);
        }
        let frame = self.draw(engine, vec![]);
        egui::pos2(
            label(&frame, "Send").left() + 8.,
            label(&frame, "Delete").center().y,
        )
    }
}

type Observations = Arc<Mutex<Vec<(u32, Instant)>>>;

fn observe(engine: &mut Engine, name: &str, events: Observations) -> tokio::task::JoinHandle<()> {
    let mut pipe = connect(engine, name, "virtual", None, false);
    let status = mock_status(name, "virtual", None, false);
    engine.runtime().spawn(async move {
        while let Ok(request) = read_message::<_, Request>(&mut pipe).await {
            let reply = match request.command {
                protocol::Command::Send { frame } => {
                    assert_eq!(frame.data, [1, 2, 3]);
                    events.lock().unwrap().push((frame.id, Instant::now()));
                    Reply::Ok
                }
                protocol::Command::Clients => Reply::Clients {
                    clients: Vec::new(),
                },
                protocol::Command::Status => Reply::Status {
                    status: status.clone(),
                },
                _ => panic!("Unexpected command"),
            };
            respond(&mut pipe, request.id, reply).await;
        }
    })
}

fn disconnect(engine: &mut Engine, peer: tokio::task::JoinHandle<()>) {
    engine.disconnect();
    engine.runtime().block_on(async {
        tokio::time::timeout(TIMEOUT, peer).await.unwrap().unwrap();
    });
    assert!(engine.errors.is_empty(), "{:?}", engine.errors);
}

#[test]
fn transmit_table_cyclic_timing_one_shot_and_reconnect() {
    let mut engine = Engine::new().unwrap();
    let name = format!("cyder_cycle_{}", std::process::id());
    let events = Observations::default();
    let peer = observe(&mut engine, &name, events.clone());
    let count = |id| {
        events
            .lock()
            .unwrap()
            .iter()
            .filter(|(frame, _)| *frame == id)
            .count()
    };

    // A marker confirms that the preceding Cancel has reached the scheduler.
    const MARKER: u32 = 0x700;
    for (index, period) in [1, 5, 10, 20].into_iter().enumerate() {
        let id = 0x100 + period as u32;
        let mut table = Table::default();
        let send = table.prepare(&mut engine, id, period);
        table.click(&mut engine, send);
        wait_for(&mut engine, |_| count(id) >= 12);
        table.click(&mut engine, send);
        engine
            .send(Command::Send(CanFrame::new(MARKER, &[1, 2, 3]).unwrap()))
            .unwrap();
        wait_for(&mut engine, |_| count(MARKER) == index + 1);
        let stamps: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|(frame, _)| *frame == id)
            .map(|(_, time)| *time)
            .collect();
        let mut ms: Vec<_> = stamps
            .windows(2)
            .map(|w| (w[1] - w[0]).as_secs_f64() * 1e3)
            .collect();
        ms.sort_by(f64::total_cmp);
        // Test builds use the Tokio scheduler clock to support paused-time tests.
        // Report host timing for diagnostics without imposing a CI latency SLA.
        println!(
            "requested={period}ms frames={} mean={:.3}ms median={:.3}ms p95={:.3}ms max={:.3}ms",
            stamps.len(),
            ms.iter().sum::<f64>() / ms.len() as f64,
            ms[ms.len() / 2],
            ms[ms.len() * 95 / 100],
            ms.last().unwrap()
        );
    }
    let mut shot = Table::default();
    let send = shot.prepare(&mut engine, 0x200, 0);
    for expected in 1..=2 {
        shot.click(&mut engine, send);
        wait_for(&mut engine, |_| count(0x200) >= expected);
    }
    let mut table = Table::default();
    let first = table.prepare(&mut engine, 0x300, 5);
    let second = table.prepare(&mut engine, 0x301, 7);
    table.click(&mut engine, first);
    table.click(&mut engine, second);
    wait_for(&mut engine, |_| count(0x300) >= 6 && count(0x301) >= 6);
    assert_eq!(table.tx.active_count(), 2);
    disconnect(&mut engine, peer);
    // Replace the adapter without giving the UI a disconnected frame.
    let before = (count(0x300), count(0x301));
    let peer = observe(&mut engine, &name, events.clone());
    table.tx.tick(&mut engine);
    assert_eq!(table.tx.active_count(), 0);
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(before, (count(0x300), count(0x301)));

    table.click(&mut engine, first);
    wait_for(&mut engine, |_| count(0x300) >= before.0 + 3);
    assert_eq!(count(0x301), before.1);
    table.click(&mut engine, second);
    wait_for(&mut engine, |_| count(0x301) >= before.1 + 3);
    let frame = table.draw(&mut engine, vec![]);
    crate::popup::testing::button_pos(&frame, "2 cyclic");
    table.click(
        &mut engine,
        crate::popup::testing::button_pos(&frame, "Stop All TX"),
    );
    assert_eq!(table.tx.active_count(), 0);
    assert!(engine.tx_stopping());
    assert!(
        engine
            .send(Command::Send(CanFrame::new(MARKER, &[1, 2, 3]).unwrap()))
            .is_err()
    );
    wait_for(&mut engine, |e| !e.tx_stopping());
    let stopped = (count(0x300), count(0x301));
    engine
        .send(Command::Send(CanFrame::new(MARKER, &[1, 2, 3]).unwrap()))
        .unwrap();
    wait_for(&mut engine, |_| count(MARKER) == 5);
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(stopped, (count(0x300), count(0x301)));
    table.click(&mut engine, second);
    wait_for(&mut engine, |_| count(0x301) >= stopped.1 + 3);
    disconnect(&mut engine, peer);
    table.tx.tick(&mut engine);
    assert_eq!(table.tx.active_count(), 0);
    assert_eq!(count(0x300), stopped.0);
    assert_eq!(count(0x200), 2);
    let events = events.lock().unwrap();
    for (period, marker) in [1, 5, 10, 20]
        .into_iter()
        .zip(events.iter().filter(|(id, _)| *id == MARKER))
    {
        assert!(
            !events
                .iter()
                .any(|(id, time)| *id == 0x100 + period && *time > marker.1),
            "Cyclic frame still active after cancel"
        );
    }
}

#[test]
fn stop_all_preserves_capture_and_transport_failure_disarms_rows() {
    let mut engine = Engine::new().unwrap();
    let name = format!("cyder_stop_{}", std::process::id());
    let mut pipe = connect(&mut engine, &name, "virtual", None, false);
    let mut table = Table::default();
    let send = table.prepare(&mut engine, 0x300, 5);
    let dir = tempfile::tempdir().unwrap();
    let paths = engine.start_recording(dir.path(), 0, "csv").unwrap();
    engine.set_plotted([Id(0x456, false)].into_iter().collect());
    table.click(&mut engine, send);
    let request: Request = engine.runtime().block_on(async {
        tokio::time::timeout(TIMEOUT, read_message(&mut pipe))
            .await
            .unwrap()
            .unwrap()
    });
    // The scheduler must not acknowledge a stop before the last write has returned.
    table.tx.stop_all(&mut engine);
    engine.tick();
    assert!(engine.tx_stopping());
    engine
        .runtime()
        .block_on(respond(&mut pipe, request.id, Reply::Ok));
    wait_for(&mut engine, |e| !e.tx_stopping());
    deliver(
        &engine,
        &mut pipe,
        1,
        CanFrame::new(0x456, &[42]).unwrap(),
        10,
        None,
    );
    wait_for(&mut engine, |e| e.received == 1);
    assert!(engine.recording);
    assert_eq!(engine.plot_frames.len(), 1);
    engine.stop_recording().unwrap();
    assert!(
        std::fs::read_to_string(&paths[0])
            .unwrap()
            .contains("456#2A")
    );

    table.click(&mut engine, send);
    assert_eq!(table.tx.active_count(), 1);
    drop(pipe);
    let start = Instant::now();
    while engine.connected().is_some() {
        engine.tick();
        assert!(start.elapsed() < TIMEOUT);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!engine.errors.is_empty());
    table.tx.tick(&mut engine);
    assert_eq!(table.tx.active_count(), 0);
}
