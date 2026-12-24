use super::*;
use crate::databases::Draft;
use std::fs;

#[test]
fn map_conflicts_include_both_definitions_and_respect_bus_and_format() {
    let d = tempfile::tempdir().unwrap();
    let battery = d.path().join("battery.dbc");
    fs::write(
        &battery,
        fs::read_to_string("tests/timeline.dbc")
            .unwrap()
            .replace("BO_ 291", "BO_ 2"),
    )
    .unwrap();
    let mut draft = Draft {
        active: 1,
        files: vec![
            (1, battery.clone()),
            (1, "examples/imu.dbc".into()),
            (2, "tests/timeline.dbc".into()),
        ],
        ..Default::default()
    };
    let std = CanFrame::new(2, &[1; 8]).unwrap();
    let ext = CanFrame::new_eff(2, &[1; 8]).unwrap();
    let parser = draft.stage().unwrap().finish().unwrap().parser();
    assert_eq!(parser.signals(&std).unwrap().message.name, "Power");
    assert_eq!(parser.signals(&ext).unwrap().message.name, "ProductInfo");
    let other = d.path().join("supplier.dbc");
    fs::write(
        &other,
        fs::read_to_string(&battery)
            .unwrap()
            .replace("Power:", "Other:"),
    )
    .unwrap();
    draft.files.push((1, other.clone()));
    let error = draft.stage().unwrap().finish().err().unwrap();
    for name in [
        "battery.dbc",
        "supplier.dbc",
        "standard 002",
        "Power",
        "Other",
        "Voltage",
    ] {
        assert!(error.contains(name));
    }
    draft.choices.insert((1, 2), None);
    let parser = draft.stage().unwrap().finish().unwrap().parser();
    assert!(parser.signals(&std).is_none());
    assert!(parser.signals(&ext).is_some());
    draft.choices.insert((1, 2), Some(3));
    let parser = draft.stage().unwrap().finish().unwrap().parser();
    assert_eq!(parser.signals(&std).unwrap().message.name, "Other");
    let text = fs::read_to_string(&other).unwrap();
    fs::write(&other, format!("{text}\nBO_ 2 Duplicate: 8 ECU\n")).unwrap();
    assert!(draft.stage().err().unwrap().contains("Duplicate"));
}

#[test]
fn map_reload_waits_for_tx_and_marks_exact_frame_boundary_during_capture() {
    let mut engine = Engine::new().unwrap();
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("power.dbc");
    let src = fs::read_to_string("tests/timeline.dbc").unwrap();
    fs::write(&path, &src).unwrap();
    engine.load_dbc(Some(path.clone())).unwrap();
    let old = engine.parser.clone();
    engine
        .select_messages(Selection {
            messages: Some(["Power".into()].into()),
            non_decoded: false,
        })
        .unwrap();
    let paths = begin(&mut engine, d.path(), "mf4", 2, Scope::All);
    let (stops, mut stop) = mpsc::unbounded_channel();
    let (commands, _) = mpsc::unbounded_channel();
    engine.interface = "can0".into();
    engine.connection = Some(Connection {
        stops,
        commands,
        stopping: None,
        task: engine.runtime.spawn(std::future::pending()),
    });
    for n in 1..=100u64 {
        if n == 15 {
            fs::write(&path, "malformed").unwrap();
            assert!(engine.load_dbc(Some(path.clone())).is_err());
            let conflict = Draft {
                active: 1,
                files: vec![
                    (1, "tests/timeline.dbc".into()),
                    (1, "tests/multiplex.dbc".into()),
                ],
                ..Default::default()
            };
            assert!(conflict.stage().unwrap().finish().is_err());
            assert!(!engine.tx_stopping());
            assert_eq!(engine.parser.digest, old.digest);
            assert!(!engine.selection().non_decoded);
        }
        if n == 40 {
            fs::write(
                &path,
                src.replace("0.001", "0.002")
                    .replace(" SG_ Speed : 16|16@1+ (1,0) [0|65535] \"rpm\" ECU", ""),
            )
            .unwrap();
            engine.load_dbc(Some(path.clone())).unwrap();
            assert!(engine.tx_stopping());
        }
        if n == 51 {
            assert_eq!(engine.parser.digest, old.digest);
            stop.try_recv().unwrap().send(()).unwrap();
            engine.tick();
            assert!(!engine.tx_stopping() && engine.connected().is_some());
            assert_ne!(engine.parser.digest, old.digest);
        }
        let frame = CanFrame::new(291, &n.to_le_bytes()).unwrap();
        engine
            .capture
            .lock()
            .unwrap()
            .receive("can0", stamp(frame, n * 100));
    }
    engine.connection.take().unwrap().task.abort();
    engine.collect();
    assert_eq!(engine.received, 100);
    assert_eq!(engine.history.len(), 100);
    engine.stop_recording().unwrap();
    let log = metadata(&paths[0]);
    assert_eq!(log.len(), 3);
    assert_eq!(log[0]["database"], old.digest);
    assert_eq!(log[1]["event"], "database");
    assert_eq!(log[1]["database"], engine.parser.digest);
    assert_eq!(log[1]["written"], 50);
    assert_eq!(log[2]["written"], 100);
    let active = AtomicBool::new(false);
    let mut raw = reader::Capture::open(&paths[0], &active).unwrap();
    let mut decoded = reader::Capture::open(&paths[1], &active).unwrap();
    assert!(raw.info().groups[1].name.ends_with("[map 1]"));
    for (g, parser) in [&old, &engine.parser].into_iter().enumerate() {
        assert_eq!(raw.info().groups[g].records, 50);
        assert_eq!(decoded.info().groups[g].records, 50);
        for r in 0..50 {
            let n = g as u64 * 50 + r + 1;
            let row = raw.row(g, r, parser).unwrap();
            let recorded = decoded.row(g, r, parser).unwrap();
            assert_eq!(row.samples.len(), 2 - g);
            assert_eq!(row.frame.unwrap().data(), n.to_le_bytes());
            assert_eq!(
                row.samples[0].value,
                n as f64 * if g == 0 { 0.001 } else { 0.002 }
            );
            assert_eq!(recorded.samples[0].value, row.samples[0].value);
        }
    }
    if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
        assert!(
            std::process::Command::new(python)
                .arg("tests/verify_map.py")
                .args(paths)
                .status()
                .unwrap()
                .success()
        );
    }
}
