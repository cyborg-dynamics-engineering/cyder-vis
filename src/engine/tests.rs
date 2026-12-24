use super::*;
use crate::live::Live;
use crate::recording::{reader, session::log_path};
use std::sync::atomic::AtomicBool;

fn stamp(mut frame: CanFrame, us: u64) -> CanFrame {
    frame.set_timestamp(Some(us));
    frame
}

fn begin(engine: &mut Engine, path: &Path, format: &str, mode: i32, scope: Scope) -> Vec<PathBuf> {
    let recorder = Recorder::start(
        path,
        mode,
        format,
        engine.parser.clone(),
        engine.timeline.origin(),
    )
    .unwrap();
    let paths = recorder.paths.clone();
    engine
        .capture
        .lock()
        .unwrap()
        .start(recorder, scope, "can0")
        .unwrap();
    engine.collect();
    assert!(engine.recording);
    paths
}

fn metadata(file: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(log_path(file))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn recording_scope_covers_10000_frames_in_both_formats_with_live_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut outputs = Vec::new();
    for scope in [Scope::All, Scope::FollowFilters] {
        for format in ["csv", "mf4"] {
            let mut engine = Engine::new().unwrap();
            engine.load_dbc(Some("tests/multiplex.dbc".into())).unwrap();
            let select = |name: &str| Selection {
                messages: Some([name.to_owned()].into_iter().collect()),
                non_decoded: true,
            };
            engine.select_messages(select("Mux")).unwrap();
            engine.filter_trace("123:7FF,124:7FF").unwrap();
            let paths = begin(&mut engine, dir.path(), format, 2, scope);
            assert_eq!(paths.len(), 2);
            assert_ne!(paths[0], paths[1]);
            let mut expected = Vec::new();
            let mut frozen = 0;
            for n in 0..10_000u32 {
                if n == 4000 {
                    engine.collect();
                    frozen = engine.received;
                    engine.display_paused = true;
                }
                if n == 5000 {
                    engine.select_messages(select("Scaled")).unwrap();
                    engine.filter_trace("124:7FF,456:7FF").unwrap();
                    assert!(engine.filter_trace("not:a:rule").is_err());
                }
                if n == 6000 {
                    engine.collect();
                    assert_eq!(engine.received, frozen);
                    assert!(
                        engine
                            .history
                            .iter()
                            .all(|f| f.timestamp().unwrap() < 400_000)
                    );
                    assert!(engine.recording);
                    engine.display_paused = false;
                    engine.collect();
                    assert!(engine.received > frozen);
                }
                let id = match n % 10 {
                    9 => 0x456,
                    x if x % 2 == 0 => 0x123,
                    _ => 0x124,
                };
                let mut data = [0; 8];
                data[0] = (n % 2) as u8;
                data[4..].copy_from_slice(&n.to_le_bytes());
                let frame = stamp(CanFrame::new(id, &data).unwrap(), u64::from(n) * 100);
                engine.capture.lock().unwrap().receive("can0", frame);
                if scope == Scope::All || (n < 5000 && id == 0x123) || (n >= 5000 && id != 0x123) {
                    expected.push(n);
                }
            }
            engine.stop_recording().unwrap();
            let log = metadata(&paths[0]);
            assert_eq!(log[0]["scope"], scope.label());
            let end = log.last().unwrap();
            assert_eq!(end["event"], "finish");
            assert_eq!(end["delivered"], 10_000);
            assert_eq!(end["written"], expected.len());
            assert_eq!(end["filtered"], 10_000 - expected.len());
            if scope == Scope::FollowFilters {
                assert_eq!(log.len(), 5);
                assert_eq!(log[1]["messages"][0], "Mux");
                assert_eq!(log[2]["delivered"], 5000);
                assert_eq!(log[2]["trace"], "123:7FF,124:7FF");
                assert_eq!(log[3]["messages"][0], "Scaled");
                assert_eq!(log[3]["trace"], "124:7FF,456:7FF");
                assert_eq!(log[3]["delivered"], 5000);
                assert!(log.windows(2).all(|w| w[0]["elapsed_us"].as_u64().unwrap()
                    <= w[1]["elapsed_us"].as_u64().unwrap()));
            }
            let actual: Vec<_> = if format == "mf4" {
                let mut file = reader::Capture::open(&paths[0], &AtomicBool::new(false)).unwrap();
                (0..file.info().groups[0].records)
                    .map(|i| {
                        let frame = file
                            .row(0, i, &CanParser::default())
                            .unwrap()
                            .frame
                            .unwrap();
                        u32::from_le_bytes(frame.data()[4..].try_into().unwrap())
                    })
                    .collect()
            } else {
                std::fs::read_to_string(&paths[0])
                    .unwrap()
                    .lines()
                    .skip(1)
                    .map(|line| {
                        let data = line.split_once('#').unwrap().1.trim_end_matches('"');
                        u32::from_str_radix(&data[8..], 16).unwrap().swap_bytes()
                    })
                    .collect()
            };
            assert_eq!(actual, expected);
            outputs.push(paths[0].clone());
        }
    }
    if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
        let result = std::process::Command::new(python)
            .arg("tests/verify_scope.py")
            .args(&outputs)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
fn record_all_preserves_delivered_error_and_remote_frames_while_hidden() {
    let dir = tempfile::tempdir().unwrap();
    for format in ["csv", "mf4"] {
        let mut engine = Engine::new().unwrap();
        engine.filter_trace("123:C00007FF").unwrap();
        let paths = begin(&mut engine, dir.path(), format, 0, Scope::All);
        engine.display_paused = true;
        for frame in [
            CanFrame::new_error(4).unwrap(),
            CanFrame::new_remote(0x456, 8, false).unwrap(),
        ] {
            engine.capture.lock().unwrap().receive("can0", frame);
        }
        engine.stop_recording().unwrap();
        if format == "mf4" {
            let mut file = reader::Capture::open(&paths[0], &AtomicBool::new(false)).unwrap();
            let parser = CanParser::new();
            assert!(file.row(0, 0, &parser).unwrap().frame.unwrap().is_error());
            let remote = file.row(1, 0, &parser).unwrap().frame.unwrap();
            assert!(remote.is_rtr());
            assert_eq!(remote.dlc(), 8);
        } else {
            let text = std::fs::read_to_string(&paths[0]).unwrap();
            assert!(text.contains("20000004#") && text.contains("456#R8"));
        }
    }
}

#[test]
fn latest_values_are_separate_from_recording_trace_and_plot_samples() {
    let mut engine = Engine::new().unwrap();
    let standard = Id(0x123, false);
    let extended = Id(0x123, true);
    engine.set_plotted([extended].into_iter().collect());
    {
        let mut capture = engine.capture.lock().unwrap();
        for us in 0..=1000 {
            capture.receive("test", stamp(CanFrame::new(0x123, &[0]).unwrap(), us));
            capture.receive("test", stamp(CanFrame::new_eff(0x123, &[1]).unwrap(), us));
        }
        capture.receive("test", stamp(CanFrame::new_eff(0x123, &[2]).unwrap(), 1));
    }
    engine.collect();
    assert_eq!(engine.received, 2003);
    assert_eq!(engine.rows.len(), 2);
    assert_eq!(Id::of(&engine.rows[0].frame), standard);
    assert_eq!(engine.rows[1].frame.data(), [1]);
    assert_eq!(engine.history.len(), 100);
    assert_eq!(engine.history.back().unwrap().data(), [2]);
    assert_eq!(engine.plot_frames.len(), 1001);
    engine.clear(Some(standard));
    assert_eq!(engine.rows.len(), 1);
    assert_eq!(Id::of(&engine.rows[0].frame), extended);
    engine.clear(None);
    assert!(engine.rows.is_empty());
    assert_eq!(engine.history.len(), 100);
}

#[test]
fn reload_preserves_selection_and_failed_load_keeps_a_working_database() {
    let mut engine = Engine::new().unwrap();
    let path = PathBuf::from("tests/transmit.dbc");
    engine.load_dbc(Some(path.clone())).unwrap();
    engine
        .select_messages(Selection {
            messages: Some(HashSet::new()),
            non_decoded: false,
        })
        .unwrap();
    let generation = engine.dbc_generation;
    engine.load_dbc(Some(path.clone())).unwrap();
    assert!(engine.load_dbc(Some("tests/missing.dbc".into())).is_err());
    assert_eq!(engine.dbc_generation, generation);
    assert_eq!(engine.dbc_path, Some(path));
    assert!(engine.parser.dbc().is_some());
    assert!(!engine.selection().non_decoded);
    engine.load_dbc(None).unwrap();
    assert!(engine.selection().non_decoded);
    assert!(engine.parser.dbc().is_none());
}

// Run in release mode with --nocapture to compare UI changes on the same host.
// Timings are diagnostic. The assertions cover coalescing and virtualization.
#[test]
fn receive_table_workload() {
    let mut engine = Engine::new().unwrap();
    let ctx = egui::Context::default();
    let mut live = Live::default();
    let mut times = Vec::new();
    let mut visible = 0;
    for tick in 0..110u64 {
        {
            let mut capture = engine.capture.lock().unwrap();
            for id in 100..300u32 {
                let payload: [u8; 8] =
                    std::array::from_fn(|j| (id as usize + tick as usize + j) as u8);
                capture.receive(
                    "test",
                    stamp(
                        CanFrame::new(id, &payload).unwrap(),
                        1_000_000 + tick * 50_000,
                    ),
                );
            }
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280., 584.),
            )),
            ..Default::default()
        };
        let start = Instant::now();
        engine.collect();
        live.update(&mut engine);
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| live.table(ui, &mut engine));
        });
        if tick == 0 {
            visible=output.shapes.iter().filter(|s|matches!(&s.shape,egui::Shape::Text(text) if text.galley.text().starts_with("0x") && text.galley.text().len()==5)).count();
        }
        let mesh = ctx.tessellate(output.shapes, output.pixels_per_point);
        if tick >= 10 {
            times.push(start.elapsed());
        }
        assert!(!mesh.is_empty());
        assert_eq!(engine.rows.len(), 200);
        assert_eq!(
            engine.rows[199].frame.timestamp(),
            Some(1_000_000 + tick * 50_000)
        );
    }
    assert!((1..30).contains(&visible));
    times.sort_unstable();
    println!(
        "200 changing CAN IDs, {visible} rows drawn, median {:?}, p95 {:?}",
        times[50], times[94]
    );
}
