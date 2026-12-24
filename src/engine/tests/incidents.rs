use super::*;
use crate::incident::{Arm, Config, Info, Level};

fn prepare(state: &mut Capture, path: &Path, config: Config) {
    let mut parser = CanParser::new();
    parser.open_dbc("tests/multiplex.dbc".into()).unwrap();
    state.timing.connect("can0", &parser, 0);
    if let Some(id) = config.heartbeat {
        state
            .timing
            .configure(
                id,
                Some(Some(Rule {
                    period_ms: 10,
                    timeout_ms: 30,
                    grace_ms: 50,
                })),
                0,
            )
            .unwrap();
    }
    state
        .incidents
        .arm(
            Arm {
                config,
                directory: path.to_owned(),
                interface: "can0".into(),
                origin: Timeline::new(1_700_000_000_000_000_000).origin(),
                parser,
            },
            0,
            state.health,
            &state.timing.view,
        )
        .unwrap();
}

fn latest(state: &Capture) -> PathBuf {
    state.incidents.state.path.clone().unwrap()
}

#[test]
fn incidents_hidden_heartbeat_timeout_recovery_exact_window_and_manual_rearm() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::new().unwrap();
    engine.load_dbc(Some("tests/multiplex.dbc".into())).unwrap();
    engine.filter_trace("777:7ff").unwrap();
    engine.display_paused = true;
    let mut expected = Vec::new();
    let mut state = engine.capture.lock().unwrap();
    prepare(
        &mut state,
        dir.path(),
        Config {
            heartbeat: Some(Id(0x123, false)),
            ..Default::default()
        },
    );
    for n in 0..1602u32 {
        if n == 1050 {
            drop(state);
            engine
                .select_messages(Selection {
                    messages: Some(HashSet::new()),
                    non_decoded: false,
                })
                .unwrap();
            state = engine.capture.lock().unwrap();
        }
        let us = u64::from(n) * 10_000;
        for id in [0x123, 0x456] {
            if id == 0x123 && (1100..1120).contains(&n) {
                continue;
            }
            state.receive(
                "can0",
                stamp(CanFrame::new(id, &n.to_le_bytes()).unwrap(), us),
            );
            if n >= 102 {
                expected.push((id, n));
            }
        }
    }
    assert!(state.history.is_empty() && state.incidents.state.capturing);
    state.advance(16_020_000);
    assert!(state.incidents.state.armed && !state.incidents.state.capturing);
    let first = latest(&state);
    let clip = Info::read(&first).unwrap();
    assert!(clip.complete && !clip.reduced_history && !clip.short_post);
    assert_eq!((clip.start_us, clip.end_us), (1_020_000, 16_020_000));
    assert_eq!(clip.markers.len(), 2);
    assert_eq!(clip.markers[0].time_us, 11_020_000);
    assert!(clip.markers[0].reason.contains("Timeout"));
    assert_eq!(clip.markers[1].time_us, 11_200_000);
    assert!(clip.markers[1].reason.contains("Recovery"));
    let mut file = reader::Capture::open(&first, &AtomicBool::new(false)).unwrap();
    assert_eq!(file.info().start_time_ns, clip.epoch_ns.to_string());
    assert_eq!(file.info().groups[0].records, expected.len() as u64);
    for (i, (id, n)) in expected.into_iter().enumerate() {
        let row = file.row(0, i as u64, &engine.parser).unwrap();
        assert!((row.fields[0].parse::<f64>().unwrap() - f64::from(n) / 100.).abs() < 1e-8);
        let frame = row.frame.unwrap();
        assert_eq!(frame.id(), id);
        assert_eq!(frame.data(), &n.to_le_bytes());
    }
    if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
        assert!(
            std::process::Command::new(python)
                .arg("tests/verify_incident.py")
                .arg(&first)
                .status()
                .unwrap()
                .success()
        );
    }
    state.trigger(16_025_000, None, true);
    state.advance(21_025_000);
    let second = latest(&state);
    assert_ne!(first, second);
    assert!(first.exists() && !state.incidents.state.capturing);
    let clip = Info::read(&second).unwrap();
    assert_eq!(clip.markers[0].reason, "Manual marker");
    assert_eq!(clip.markers[0].time_us, 16_025_000);
    assert!(clip.complete && !clip.short_post);
}

#[test]
fn incidents_hysteresis_ignores_inactive_branches_and_overlaps_do_not_extend() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = Capture::default();
    prepare(
        &mut state,
        dir.path(),
        Config {
            post_ms: 10,
            rearm: false,
            level: Some(Level {
                id: Id(0x123, false),
                signal: "A".into(),
                limit: 50.,
                hysteresis: 5.,
            }),
            ..Default::default()
        },
    );
    for (n, (mode, value)) in [
        (1, 70),
        (0, 49),
        (0, 50),
        (0, 46),
        (0, 51),
        (1, 40),
        (0, 50),
        (0, 45),
        (0, 55),
    ]
    .into_iter()
    .enumerate()
    {
        state.receive(
            "can0",
            stamp(
                CanFrame::new(0x123, &[mode, value, 0, 0, 0, 0, 0, 0]).unwrap(),
                1000 * n as u64,
            ),
        );
    }
    state.trigger(9_000, None, true);
    state.advance(12_000);
    assert!(!state.incidents.state.armed);
    let clip = Info::read(&latest(&state)).unwrap();
    assert!(clip.reduced_history && clip.complete && !clip.short_post);
    assert_eq!(clip.frames, 9);
    assert_eq!(
        clip.markers.iter().map(|m| m.time_us).collect::<Vec<_>>(),
        [2000, 8000, 9000]
    );
    assert!(clip.markers[0].reason.contains("A reached"));
}

#[test]
fn incidents_capacity_loss_rotation_and_orderly_stop() {
    let dir = tempfile::tempdir().unwrap();
    let unrelated = dir.path().join("unrelated.mf4");
    std::fs::write(&unrelated, b"keep").unwrap();
    let mut state = Capture::default();
    state.update_health(Metrics {
        bus: Some("active"),
        ..Default::default()
    });
    prepare(
        &mut state,
        dir.path(),
        Config {
            pre_ms: 10,
            post_ms: 1,
            capacity: 3,
            keep: 2,
            bus_changes: true,
            ..Default::default()
        },
    );
    for t in 0..30 {
        state.receive("can0", stamp(CanFrame::new(1, &[0]).unwrap(), t * 1000));
        assert!(state.incidents.state.retained <= 3);
    }
    state.update_health(Metrics {
        bus: Some("bus-off"),
        service_drops: Some(2),
        ..Default::default()
    });
    state.advance(30_000);
    let first = latest(&state);
    assert!(!Info::read(&first).unwrap().complete);
    state.advance(31_000);
    let clip = Info::read(&first).unwrap();
    assert!(clip.reduced_history && clip.complete);
    assert_eq!(clip.frames, 3);
    assert!(clip.markers[0].reason.contains("bus-off"));
    assert_eq!(clip.gaps.len(), 2);
    assert!(clip.gaps[0].reason.contains("2 service drops"));
    state.trigger(50_000, None, true);
    assert_eq!(state.incidents.state.retained, 0);
    let second = latest(&state);
    state.trigger(52_000, None, true);
    state.incidents.stop(52_200).unwrap();
    let third = latest(&state);
    assert!(!first.exists() && !first.with_extension("trigger.json").exists());
    assert!(unrelated.exists() && second.exists() && third.exists());
    assert_ne!(second, third);
    assert_eq!(dir.path().read_dir().unwrap().count(), 5);
    let clip = Info::read(&third).unwrap();
    assert!(clip.complete && clip.short_post && !clip.gaps.is_empty());
    assert_eq!(clip.end_us, 52_200);
    reader::Capture::open(&third, &AtomicBool::new(false)).unwrap();
}

#[test]
fn incidents_unavailable_disk_disarms_and_reports_the_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = Capture::default();
    prepare(&mut state, dir.path(), Config::default());
    dir.close().unwrap();
    state.trigger(100, None, true);
    assert!(
        state
            .failure
            .unwrap()
            .contains("Triggered recording stopped")
    );
    assert!(!state.incidents.state.armed && state.incidents.state.warning.is_some());
}
