use super::*;
use crate::live::Live;
use crate::recording::{reader, session::log_path};
use std::sync::atomic::AtomicBool;

mod incidents;
mod maps;
mod pair;

#[test]
fn fd_trace_retains_the_last_byte_and_separates_fd_timing_counts() {
    let mut c = Capture::default();
    c.timing.connect("can0", &CanParser::default(), 0);
    c.trace_filter = TraceFilter::parse("can0,@fd,@brs,@esi,123:7FF").unwrap();
    let mut data = [0; 64];
    for n in 0..3 {
        data[63] = n;
        let f = CanFrame::fd(291, false, if n == 0 { 0 } else { 3 }, &data).unwrap();
        assert!(!TraceFilter::parse("@classic").unwrap().matches(&f, "can0"));
        c.receive("can0", stamp(f, u64::from(n) * 100));
    }
    c.receive("can0", stamp(CanFrame::new(291, &[0]).unwrap(), 300));
    assert_eq!(c.history.len(), 2);
    assert_eq!(c.history[1].changed, 1 << 63);
    let row = &c.timing.view.rows[&Id(291, false)];
    assert_eq!((row.count, row.fd_count, row.mean), (4, 3, 100.));
    assert!(TraceFilter::parse("@classic,@brs").is_err());
}

#[test]
fn imu_commands_are_single_use_targeted_and_observed_before_filters() {
    use crate::imu::Read;
    let mut engine = Engine::new().unwrap();
    engine.load_dbc(Some("examples/imu.dbc".into())).unwrap();
    engine.enable_imu();
    engine.filter_trace("123:C00007FF").unwrap();
    engine
        .select_messages(Selection {
            messages: Some(Default::default()),
            non_decoded: false,
        })
        .unwrap();
    engine.generation = 3;
    let (commands, mut observer) = mpsc::unbounded_channel();
    let (stops, mut control) = mpsc::unbounded_channel();
    engine.connection = Some(Connection {
        commands,
        stops,
        stopping: None,
        task: engine.runtime.spawn(std::future::pending()),
    });
    assert!(engine.request_imu(Read::Product, 2).is_err());
    assert!(observer.try_recv().is_err());
    engine.request_imu(Read::Product, 3).unwrap();
    assert!(engine.request_imu(Read::Config, 3).is_err());
    let Command::Send(f) = observer.try_recv().unwrap() else {
        panic!()
    };
    assert!(f.id() == 0xfff02 && f.data().is_empty() && f.is_extended());
    let mut rx = CanFrame::new_eff(2, &[0; 8]).unwrap();
    rx.meta.event = Kind::Rx;
    {
        let mut state = engine.capture.lock().unwrap();
        state.write_event("can0", engine.start, f, Kind::Accepted);
        state.receive_at("can0", engine.start.elapsed().as_micros() as u64, rx);
    }
    assert!(engine.inspection().unwrap().result.contains("Success"));
    engine.request_imu(Read::Config, 3).unwrap();
    let Command::Send(f) = observer.try_recv().unwrap() else {
        panic!()
    };
    assert!(f.id() == 0x40802 && f.data().is_empty() && f.is_extended());
    engine.stop_all_tx();
    assert!(control.try_recv().is_ok());
    assert!(engine.inspection().unwrap().result.contains("Stopped"));
    assert!(observer.try_recv().is_err());
    engine.connection.take().unwrap().task.abort();
}

#[test]
fn project_after_local_adapter_remap_keeps_timing_portable_and_never_selects_the_old_name() {
    let mut previous = Engine::new().unwrap();
    previous.interface = "renamed-bench".into();
    let mut ready = Engine::new().unwrap();
    let id = Id(0x123, false);
    let rule = Rule {
        period_ms: 10,
        timeout_ms: 30,
        grace_ms: 40,
    };
    ready.load_expectations(vec![(id, Some(rule))]).unwrap();
    MOCK_IO.set(Some((0, 0)));
    previous.replace_offline(ready);
    assert!(previous.interface().is_empty() && previous.connected().is_none());
    let mut capture = previous.capture.lock().unwrap();
    // A user later chooses a different local name. Only the logical rule travels.
    capture.timing.connect("local-can3", &previous.parser, 0);
    assert_eq!(capture.timing.view.rows[&id].rule, Some(rule));
    assert!(!capture.timing.overrides.contains_key("renamed-bench"));
    assert_eq!(MOCK_IO.replace(None), Some((0, 0)));
}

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
fn timing_continues_when_the_only_heartbeat_is_hidden_paused_and_then_silent() {
    use crate::timing::{Change, Status};
    let mut engine = Engine::new().unwrap();
    engine.load_dbc(Some("tests/multiplex.dbc".into())).unwrap();
    engine
        .select_messages(Selection {
            messages: Some(HashSet::new()),
            non_decoded: false,
        })
        .unwrap();
    engine.filter_trace("456:7ff").unwrap();
    engine.display_paused = true;
    let id = Id(0x123, false);
    let start = 10_000_000;
    engine
        .capture
        .lock()
        .unwrap()
        .timing
        .connect("test", &engine.parser, start);
    engine
        .set_timing(
            id,
            Some(Some(Rule {
                period_ms: 10,
                timeout_ms: 30,
                grace_ms: 50,
            })),
        )
        .unwrap();
    {
        let mut state = engine.capture.lock().unwrap();
        for n in 0..3 {
            state.receive(
                "test",
                stamp(CanFrame::new(id.0, &[0; 8]).unwrap(), start + n * 10_000),
            );
        }
        state.timing.advance(start + 50_001);
    }
    engine.collect();
    assert_eq!(engine.timing.status(id), Some(Status::Missing));
    assert_eq!(engine.timing.events.len(), 1);
    assert_eq!(engine.timing.events[0].change, Change::Timeout);
    assert!(engine.rows.is_empty() && engine.history.is_empty());
    engine.capture.lock().unwrap().receive(
        "test",
        stamp(CanFrame::new(id.0, &[0; 8]).unwrap(), start + 60_000),
    );
    engine.collect();
    assert_eq!(engine.timing.status(id), Some(Status::Current));
    assert_eq!(engine.timing.events[1].change, Change::Recovery);
}

#[test]
fn health_reconciles_drops_separately_from_filtering_and_display_eviction() {
    let mut engine = Engine::new().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let paths = begin(&mut engine, folder.path(), "csv", 0, Scope::FollowFilters);
    engine.set_plotted([Id(0x123, false)].into_iter().collect());
    engine.filter_trace("123:7FF").unwrap();
    engine.display_paused = true;
    let mut expected = Vec::new();
    {
        let mut capture = engine.capture.lock().unwrap();
        capture.history.trim(100);
        for n in 0..66_000u32 {
            // One missing before service delivery and one at local enqueue.
            if n == 65_900 || n == 65_901 {
                if n == 65_900 {
                    assert_eq!(capture.history.len(), 100);
                    assert_eq!(capture.pending.len(), 65_536);
                    assert!(capture.incomplete.is_none());
                }
                capture.update_health(Metrics {
                    service_drops: Some(1),
                    local_drops: Some(u64::from(n == 65_901)),
                    ..Default::default()
                });
                continue;
            }
            let id = if n % 1000 == 0 { 0x456 } else { 0x123 };
            if id == 0x123 {
                expected.push(n);
            }
            capture.receive(
                "can0",
                stamp(CanFrame::new(id, &n.to_be_bytes()).unwrap(), u64::from(n)),
            );
        }
    }
    engine.collect();
    assert_eq!(engine.health.lost(), 2);
    assert!(
        engine
            .incomplete
            .as_ref()
            .unwrap()
            .contains("1 service drops · 1 local drops")
    );
    engine.stop_recording().unwrap();
    let log = metadata(&paths[0]);
    let end = log.last().unwrap();
    assert_eq!(end["incomplete"], true);
    assert_eq!(end["local_loss"], 1);
    assert_eq!(end["service_loss"], 1);
    assert_eq!(end["filtered"], 66);
    assert_eq!(end["written"], expected.len());
    assert_eq!(end["delivered"], 65_998);
    let numbers: Vec<u32> = std::fs::read_to_string(&paths[0])
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| {
            u32::from_str_radix(line.split_once('#').unwrap().1.trim_end_matches('"'), 16).unwrap()
        })
        .collect();
    assert_eq!(numbers, expected);
    let next = begin(&mut engine, folder.path(), "csv", 0, Scope::All);
    engine.stop_recording().unwrap();
    assert_eq!(metadata(&next[0]).last().unwrap()["incomplete"], false);
}

#[test]
fn capture_summary_identifies_full_disk_and_premature_end() {
    let dir = tempfile::tempdir().unwrap();
    for cause in ["write_failure", "premature_end"] {
        let mut engine = Engine::new().unwrap();
        let mut recorder = Recorder::start(
            dir.path(),
            0,
            "csv",
            engine.parser.clone(),
            engine.timeline.origin(),
        )
        .unwrap();
        let file = recorder.paths[0].clone();
        if cause == "write_failure" {
            recorder.simulate_full_disk();
        }
        {
            let mut state = engine.capture.lock().unwrap();
            state.start(recorder, Scope::All, "can0").unwrap();
            state.receive("can0", CanFrame::new(1, &[1]).unwrap());
            if cause == "premature_end" {
                state.fail(cause, "adapter removed".into());
            }
        }
        engine.collect();
        assert!(!engine.recording);
        assert_eq!(engine.received, 1);
        let warning = engine.incomplete.as_deref().unwrap();
        assert!(warning.contains(if cause == "write_failure" {
            "disk full"
        } else {
            "adapter removed"
        }));
        let log = metadata(&file);
        assert_eq!(log.last().unwrap()["event"], cause);
        assert_eq!(log.last().unwrap()["incomplete"], true);
    }
}

#[test]
fn error_mask_preserves_the_error_payload_in_trace_csv_and_mf4() {
    let folder = tempfile::tempdir().unwrap();
    for format in ["csv", "mf4"] {
        let mut engine = Engine::new().unwrap();
        engine.filter_trace("0~0,#40").unwrap();
        let paths = begin(&mut engine, folder.path(), format, 0, Scope::FollowFilters);
        let data = [0x80, 2, 3, 4, 5, 6, 7, 8];
        for id in [4, 0x40] {
            engine
                .capture
                .lock()
                .unwrap()
                .receive("can0", CanFrame::error(id, &data).unwrap());
        }
        engine.collect();
        assert_eq!(engine.health.errors, 2);
        let text =
            crate::format_can_frame(engine.history.back().unwrap(), engine.timeline.origin());
        assert!(text.contains("ERR 00000040") && text.contains("80 02 03 04 05 06 07 08"));
        engine.stop_recording().unwrap();
        if format == "csv" {
            let text = std::fs::read_to_string(&paths[0]).unwrap();
            assert!(text.contains("20000040#8002030405060708"));
            assert_eq!(text.lines().count(), 2);
        } else {
            let mut file = reader::Capture::open(&paths[0], &AtomicBool::new(false)).unwrap();
            assert_eq!(file.info().groups[0].records, 1);
            let saved = file.row(0, 0, &engine.parser).unwrap().frame.unwrap();
            assert_eq!(saved.id(), 0x40);
            assert_eq!(saved.data(), data);
        }
    }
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
fn trace_sparse_matches_survive_unrelated_traffic_and_pause_during_recording() {
    let mut engine = Engine::new().unwrap();
    engine.resize_history(3);
    engine.filter_trace("can0,123:C00007FF").unwrap();
    let folder = tempfile::tempdir().unwrap();
    let paths = begin(&mut engine, folder.path(), "csv", 0, Scope::All);
    let input = |engine: &Engine, id, n: u32| {
        engine.capture.lock().unwrap().receive(
            "can0",
            stamp(CanFrame::new(id, &n.to_be_bytes()).unwrap(), u64::from(n)),
        );
    };
    input(&engine, 0x123, 0);
    for n in 1..=10_000 {
        input(&engine, 0x456, n);
    }
    engine.collect();
    assert_eq!(engine.history.len(), 1);
    assert_eq!(engine.history[0].number, 1);
    assert_eq!(engine.last_rx, Some(10_000));
    engine.display_paused = true;
    for n in 10_001..=20_000 {
        input(&engine, 0x123, n);
    }
    engine.collect();
    assert_eq!(engine.history[0].number, 1);
    assert_eq!(engine.capture.lock().unwrap().history.len(), 3);
    engine.display_paused = false;
    engine.collect();
    assert_eq!(
        engine.history.iter().map(|e| e.number).collect::<Vec<_>>(),
        [9999, 10000, 10001]
    );
    assert!(engine.filter_trace("123:xx").is_err());
    assert_eq!(engine.history.len(), 3);
    engine.filter_trace("456:7ff").unwrap();
    assert!(engine.history.is_empty());
    input(&engine, 0x456, 20_001);
    engine.collect();
    assert_eq!(engine.history[0].number, 10_002);
    engine.stop_recording().unwrap();
    assert_eq!(
        std::fs::read_to_string(&paths[0]).unwrap().lines().count(),
        20_003
    );
}

#[test]
fn latest_values_are_separate_from_recording_trace_and_plot_samples() {
    let mut engine = Engine::new().unwrap();
    engine.resize_history(100);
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
