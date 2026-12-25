use super::*;
use std::fs;

fn run(path: &Path) -> Run {
    let mut o = Options::parse(
        [
            "--interface",
            "vcan0",
            "--project",
            "examples/imu-dashboard.cydervis",
            "--output",
            "out",
            "--triggers",
        ]
        .into_iter()
        .map(OsString::from)
        .collect(),
    )
    .unwrap();
    o.out = path.to_owned();
    let mut p = recording_profile(&o.project).unwrap();
    p.format = "csv";
    p.triggers.pre_ms = 10;
    p.triggers.post_ms = 30;
    let state = configure(&o, &p).unwrap();
    Run::start(o, p, state, 1_700_000_000_000_000_000).unwrap()
}

fn payload(n: u64) -> CanFrame {
    let mut f = CanFrame::new(0x123, &n.to_le_bytes()).unwrap();
    f.set_timestamp(Some(n * 10000));
    f
}

#[test]
fn headless_matches_desktop_continuous_and_marked_windows() {
    let d = tempfile::tempdir().unwrap();
    let mut run = run(d.path());
    let mut desktop = Capture::default();
    let mut timeline = run.timeline;
    timeline.start_recording(0);
    let recorder = Recorder::start(
        d.path(),
        0,
        "csv",
        run.config.parser.clone(),
        timeline.origin(),
    )
    .unwrap();
    let csv = recorder.paths[0].clone();
    desktop.start(recorder, Scope::All, "vcan0").unwrap();
    desktop.timing.connect("vcan0", &run.config.parser, 0);
    desktop
        .incidents
        .arm(
            incident::Arm {
                config: run.config.triggers.clone(),
                directory: d.path().into(),
                interface: "vcan0".into(),
                origin: timeline.origin(),
                parser: run.config.parser.clone(),
            },
            0,
            desktop.health,
            &desktop.timing.view,
        )
        .unwrap();
    for i in 0..10 {
        if i == 3 {
            run.capture.trigger(30000, None, true);
            desktop.trigger(30000, None, true);
        }
        run.step(i * 10000, Some(payload(i)), Metrics::default())
            .unwrap();
        desktop.receive_at("vcan0", i * 10000, payload(i));
    }
    let clip = run.capture.incidents.state.path.clone().unwrap();
    let continuous = run.current.clone().unwrap();
    run.finish(Ok(())).unwrap();
    desktop
        .recorder
        .take()
        .unwrap()
        .finish(desktop.health)
        .unwrap();
    let headless = fs::read_dir(continuous)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().ends_with("-raw.csv"))
        .unwrap();
    assert_eq!(fs::read(headless.path()).unwrap(), fs::read(csv).unwrap());
    assert_eq!(
        fs::read(clip).unwrap(),
        fs::read(desktop.incidents.state.path.unwrap()).unwrap()
    );
}

#[test]
fn headless_reports_drops_disconnect_and_writer_failure() {
    for full in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let mut run = run(d.path());
        let path = run.current.clone().unwrap();
        let health = Metrics {
            local_drops: Some(7),
            ..Default::default()
        };
        run.step(0, Some(payload(0)), health).unwrap();
        assert_eq!(run.capture.health.lost(), 7);
        let e = if full {
            run.capture.recorder.as_mut().unwrap().full_disk();
            run.step(10000, Some(payload(1)), health).unwrap_err()
        } else {
            "Disconnected from vcan0".into()
        };
        let why = run.finish(Err(e)).unwrap_err().to_string();
        assert!(why.contains(if full { "disk full" } else { "Disconnected" }));
        let summary = fs::read_dir(path)
            .unwrap()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().ends_with("capture.jsonl"))
            .unwrap();
        let text = fs::read_to_string(summary.path()).unwrap();
        assert!(
            text.contains("\"local_loss\":7")
                && text.contains(if full {
                    "write_failure"
                } else {
                    "premature_end"
                })
        );
    }
}
