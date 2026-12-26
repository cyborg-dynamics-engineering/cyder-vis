use super::*;
use crate::popup::testing::{child_frame, press};
use std::time::Instant;

const RAW: &str = "tests/mf4/raw.mf4";
const DBC: &str = "tests/transmit.dbc";
const SIGNALS: &str = "tests/mf4/signals.mf4";

#[test]
fn capture_caption_tracks_the_table_time_origin() {
    let mut viewer = open(RAW);
    assert!(viewer.status.contains("relative to the file’s start time"));
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("epoch.log");
    std::fs::write(&log, "(1700000000.000000123) can0 123#AA\n").unwrap();
    request(&mut viewer, Command::Open(log));
    assert_eq!(page(&viewer).rows[0][0], "1700000000.000000123");
    assert!(viewer.status.contains("as recorded in the candump log"));
}

#[test]
fn probe_offline_plot_input_is_scoped_to_channel_format_and_filter() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("layout.log");
    std::fs::write(&path,"(1) can0 123#ABC0\n(2) can1 123#AABB\n(3) can0 00000123#0000\n(4) can0 123#1230\n(5) can0 123#00").unwrap();
    let mut browser = open(path.to_str().unwrap());
    request(&mut browser, Command::Replay);
    let pos = browser.playback.as_ref().unwrap().data.events[0];
    request(&mut browser, Command::Probe(pos));
    let input = browser.probe.take().unwrap();
    assert_eq!(input.samples.len(), 3);
    assert_eq!(input.samples[1], (3_000_000, vec![0x12, 0x30]));
    assert_eq!(input.samples[2], (4_000_000, vec![0]));
    assert_eq!(input.selected, [0xab, 0xc0]);
    assert_eq!(page(&browser).rows[0][2], "123#ABC0");
}

#[test]
fn compare_viewer_cli_and_marked_evidence_match() {
    use crate::recording::compare::Options;
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.log");
    let b = dir.path().join("b.log");
    let fixture = |offset: u32, regressed: bool| {
        let mut data = String::new();
        for n in 0..=10 {
            let stamp = format!("({offset}.{:03})", 10 * n);
            for (channel, id) in [
                ("can0", "123"),
                ("can0", "00000123"),
                ("can1", "123"),
                ("can0", "321"),
            ] {
                if regressed && (id == "321" || id == "123" && channel == "can1" && n == 5) {
                    continue;
                }
                let payload = if n < 2 {
                    "0000000000000000"
                } else {
                    "D007000000000000"
                };
                data.push_str(&format!("{stamp} {channel} {id}#{payload}\n"));
            }
        }
        data
    };
    fs::write(&a, fixture(0, false)).unwrap();
    let opts = Options {
        signal: "Power.Voltage".into(),
        rising: 1.,
        ..Default::default()
    };
    for (name, offset, regressed, loss, code) in [
        ("same", 0, false, false, 0),
        ("shifted", 3, false, false, 0),
        ("lag", 3, true, false, 1),
        ("drop", 3, true, true, 2),
    ] {
        fs::write(&b, fixture(offset, regressed)).unwrap();
        if loss {
            fs::write(
                b.with_extension("capture.jsonl"),
                "{\"event\":\"finish\",\"incomplete\":true}",
            )
            .unwrap();
        }
        let mut viewer = open(b.to_str().unwrap());
        request(&mut viewer, Command::Dbc(Some("tests/timeline.dbc".into())));
        request(&mut viewer, Command::Compare(a.clone(), opts.clone()));
        let report = viewer.comparison.report.clone().unwrap();
        assert_eq!(report.exit(), code);
        assert_eq!(report.offset_ns, Some(i128::from(offset) * 1_000_000_000));
        assert_eq!(report.overlap_us, Some([-20000, 80000]));
        assert_eq!(report.alignment[0].unwrap().us, 20000);
        let export = dir.path().join(format!("{name}.json"));
        let clip = dir.path().join(format!("{name}.mf4"));
        let mut args = vec![a.as_os_str().to_owned(), b.as_os_str().to_owned()];
        args.extend(
            [
                "--align",
                "can0/123",
                "--dbc",
                "tests/timeline.dbc",
                "--signal",
                "Power.Voltage",
                "--rising",
                "1",
                "--json",
            ]
            .into_iter()
            .map(std::ffi::OsString::from),
        );
        args.push(export.clone().into_os_string());
        args.push("--excerpt".into());
        args.push(clip.clone().into_os_string());
        assert_eq!(crate::compare(args).unwrap(), code);
        assert_eq!(fs::read_to_string(export).unwrap(), report.json().unwrap());
        if code == 1 {
            let failures: Vec<_> = report
                .metrics
                .iter()
                .filter(|m| !m.violations.is_empty())
                .collect();
            assert_eq!(failures.len(), 2);
            assert_eq!(failures[0].label, "can0/321");
            assert_eq!(failures[1].label, "can1/123");
            assert_eq!(failures[1].candidate.max_us, Some(20_000));
            assert_eq!(failures[1].limit_us, Some(11_000));
            assert_eq!(failures[1].evidence_us, 60000);
            let saved = dir.path().join("viewer.mf4");
            request(
                &mut viewer,
                Command::Evidence(saved.clone(), report.clone()),
            );
            for path in [&saved, &clip] {
                let info = crate::incident::Info::read(path).unwrap();
                assert_eq!(
                    serde_json::to_value(info.markers).unwrap(),
                    serde_json::to_value(&report.markers).unwrap()
                );
                assert_eq!(info.frames, 32);
                let mut evidence = open(path.to_str().unwrap());
                request(&mut evidence, Command::Replay);
                let data = &evidence.playback.as_ref().unwrap().data;
                assert_eq!(data.events[data.seek(60000)].us, 60000);
            }
        }
        if loss {
            assert!(!clip.exists());
        }
    }
}

#[test]
fn compare_nonoverlap_exclusions_and_explicit_gap_threshold() {
    use crate::recording::compare::Options;
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.log");
    let b = dir.path().join("b.log");
    std::fs::write(&a, "(0) can0 123#\n(1) can0 123#\n(2) can0 123#").unwrap();
    std::fs::write(&b, "(0) can0 010#\n(1) can0 123#").unwrap();
    let mut viewer = open(b.to_str().unwrap());
    request(&mut viewer, Command::Compare(a.clone(), Options::default()));
    assert_eq!(
        viewer.comparison.report.as_ref().unwrap().result,
        "inconclusive"
    );
    std::fs::write(&b, "(0) can0 123#\n(1) can0 123#").unwrap();
    let mut viewer = open(b.to_str().unwrap());
    request(
        &mut viewer,
        Command::Compare(
            a,
            Options {
                max_gap_us: 500_000,
                ..Default::default()
            },
        ),
    );
    let report = viewer.comparison.report.as_ref().unwrap();
    assert_eq!(report.result, "fail");
    assert_eq!(report.excluded_us, Some([[0, 1000000], [0, 0]]));
    assert_eq!(report.metrics[0].violations, ["gap exceeded limit"]);
}

fn wait(viewer: &mut Browser) {
    let start = Instant::now();
    while viewer.busy.is_some() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "Timed out: {:?}",
            viewer.busy
        );
        viewer.poll();
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn request(viewer: &mut Browser, command: Command) {
    assert!(!viewer.locked());
    viewer.start(command);
    assert!(viewer.busy.is_some());
    wait(viewer);
    assert!(!viewer.error, "{}", viewer.status);
}

fn page(viewer: &Browser) -> &Page {
    viewer.page.as_ref().expect("missing page")
}

fn open(path: &str) -> Browser {
    let mut viewer = Browser::default();
    assert!(viewer.index.path.is_none() && viewer.worker.is_none());
    request(&mut viewer, Command::Open(path.into()));
    viewer
}

fn window(ctx: &Context) -> Viewer {
    let mut viewer = Viewer::default();
    viewer.open(ctx);
    request(
        viewer.state.lock().as_mut().unwrap(),
        Command::Open(RAW.into()),
    );
    viewer
}

#[test]
fn opens_pages_decodes_and_recovers_from_invalid_files() {
    let mut viewer = open(RAW);
    assert_eq!(viewer.groups().len(), 3);
    assert_eq!(viewer.groups()[0].columns, ["Time", "Name", "Value"]);
    assert_eq!(page(&viewer).rows.len(), 500);
    assert_eq!(page(&viewer).rows[0][1], "Raw Frame");
    assert_eq!(page(&viewer).rows[0][2], "00010302#6F12833A0B010000");
    viewer.request_page(0, 2);
    viewer.start(Command::Open(SIGNALS.into())); // A busy request cannot change the source.
    wait(&mut viewer);
    assert_eq!(page(&viewer).offset, 500);
    viewer.request_page(0, 5);
    wait(&mut viewer);
    assert_eq!(page(&viewer).offset, 2000);
    assert_eq!(page(&viewer).rows.len(), 52);
    assert!(page(&viewer).rows[51][2].contains("##3"));
    viewer.request_page(0, 4);
    wait(&mut viewer);
    assert_eq!(page(&viewer).offset, 1500);

    request(&mut viewer, Command::Dbc(Some(DBC.into())));
    assert_eq!(page(&viewer).total, 6152);
    assert_eq!(page(&viewer).rows[0][1], "SetComplementaryFilter.alpha");
    assert_eq!(page(&viewer).rows[1][1], "SetComplementaryFilter.odr");
    assert_eq!(page(&viewer).rows[1][2], "11");
    for bad in [
        Command::Open(DBC.into()),
        Command::Open("missing.mf4".into()),
        Command::Dbc(Some(RAW.into())),
    ] {
        viewer.start(bad);
        wait(&mut viewer);
        assert!(viewer.error);
        assert_eq!(viewer.index.dbc.as_deref(), Some(Path::new(DBC)));
        assert_eq!(viewer.index.path.as_deref(), Some(Path::new(RAW)));
        assert_eq!(page(&viewer).total, 6152);
    }
    assert!(viewer.status.contains("Cannot load DBC"));

    // A decoded frame may span page boundaries.
    request(
        &mut viewer,
        Command::Page {
            group: 0,
            offset: 1,
            limit: 3,
        },
    );
    let rows = &page(&viewer).rows;
    assert_eq!(rows[0][1], "SetComplementaryFilter.odr");
    assert_eq!(rows[1][1], "SetComplementaryFilter.output_type");
    assert_eq!(rows[2][1], "SetComplementaryFilter.alpha");
    assert_eq!(rows[0][0], rows[1][0]);
    assert_ne!(rows[1][0], rows[2][0]);
    viewer.request_page(0, 2);
    wait(&mut viewer);
    assert_eq!(
        page(&viewer).rows[0][1],
        "SetComplementaryFilter.output_type"
    );
    assert_eq!(page(&viewer).rows[0][2], "1");
    for (group, token) in [(1, "200000"), (2, "#R")] {
        viewer.request_page(group, 1);
        wait(&mut viewer);
        assert_eq!(page(&viewer).rows.len(), 1);
        assert!(page(&viewer).rows[0][2].contains(token));
    }
    request(&mut viewer, Command::Dbc(None));
    assert!(viewer.index.dbc.is_none());
    assert_eq!(page(&viewer).group, 2);
    request(&mut viewer, Command::Open("tests/mf4/empty.mf4".into()));
    assert!(viewer.page.is_none() && viewer.groups().is_empty());
    assert!(viewer.status.contains("no recorded samples"));
}

fn candump(input: &str) -> Command {
    Command::Filter(FilterSpec {
        candump: input.into(),
        ..Default::default()
    })
}

#[test]
fn timeline_seek_step_play_and_slice_raw_and_stored_signals_without_io() {
    use crate::{
        can_parser::CanParser,
        engine::MOCK_IO,
        frame::CanFrame,
        incident::{Info, Marker},
        recording::Recorder,
        timestamps::Origin,
    };
    MOCK_IO.set(Some((0, 0)));
    let mut parser = CanParser::new();
    parser.open_dbc("tests/timeline.dbc".into()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin {
        epoch_ns: 1_700_000_000_000_000_000,
        offset_us: 0,
    };
    let mut rec = Recorder::start(dir.path(), 2, "mf4", parser, origin).unwrap();
    for (i, us) in [0, 12000, 24000, 36000, 48000, 108000, 120000]
        .into_iter()
        .enumerate()
    {
        let mut data = [0; 8];
        let voltage = if i == 3 {
            49_100u16
        } else {
            48_000 + 50 * (i as u16 % 2)
        };
        data[..2].copy_from_slice(&voltage.to_le_bytes());
        data[2..4].copy_from_slice(&(6000u16 + i as u16).to_le_bytes());
        let mut f = CanFrame::new(291, &data).unwrap();
        f.set_timestamp(Some(us));
        rec.record(&f, "can0", None).unwrap();
    }
    rec.finish().unwrap();
    let note = |t| Marker {
        time_us: t,
        reason: format!("Marker {t}"),
    };
    let info = Info {
        interface: "can0".into(),
        epoch_ns: origin.epoch_ns,
        start_us: 0,
        end_us: 120000,
        markers: vec![note(0), note(24000), note(108000), note(120000)],
        gaps: vec![note(80_000)],
        complete: true,
        short_post: false,
        reduced_history: false,
        frames: 7,
        omitted_notes: 0,
    };
    for (file, path) in rec.paths.iter().enumerate() {
        std::fs::write(
            path.with_extension("trigger.json"),
            serde_json::to_vec(&info).unwrap(),
        )
        .unwrap();
        let mut browser = open(path.to_str().unwrap());
        if file == 0 {
            request(
                &mut browser,
                Command::Dbc(Some("tests/timeline.dbc".into())),
            );
        }
        request(&mut browser, Command::Replay);
        let play = browser.playback.as_mut().unwrap();
        assert_eq!(play.data.events.len(), 7);
        let lane = &play.data.lanes[0];
        assert_eq!(lane.unit, "V");
        assert_eq!(play.data.lanes[1].unit, "rpm");
        assert!(lane.gaps.contains(&80_000));
        assert_eq!(lane.points[3].value, 49.1);
        assert_eq!(play.plot.select(lane, 11980).unwrap().source, Some(1));
        assert_eq!(play.plot.select(lane, 24001).unwrap().source, Some(2));
        assert_eq!(play.plot.difference().unwrap().0, 12000);
        let n = play.data.seek(23000);
        play.select(n);
        browser.show_event(n);
        assert_eq!(browser.selected, Some(4));
        let play = browser.playback.as_mut().unwrap();
        assert_eq!(play.data.row(0, 5), Some(2));
        let start = Instant::now();
        play.running = Some((start, 24000));
        assert_eq!(
            play.play(start + std::time::Duration::from_millis(13)),
            Some(3)
        );
        play.select(3);
        assert!(play.running.is_none());
        let destination = dir.path().join(format!("selected{file}.mf4"));
        request(
            &mut browser,
            Command::Slice(destination.clone(), (24000, 108000)),
        );
        let mut slice = open(destination.to_str().unwrap());
        let log = slice.index.incident.as_ref().unwrap();
        assert_eq!((log.start_us, log.end_us, log.frames), (24000, 108000, 4));
        assert_eq!(
            log.markers.iter().map(|m| m.time_us).collect::<Vec<_>>(),
            [24000, 108000]
        );
        assert_eq!(log.gaps[0].time_us, 80000);
        assert_eq!(
            slice.index.info.as_ref().unwrap().start_time_ns,
            origin.epoch_ns.to_string()
        );
        if file == 0 {
            request(&mut slice, Command::Dbc(Some("tests/timeline.dbc".into())));
        }
        request(&mut slice, Command::Replay);
        let data = &slice.playback.as_ref().unwrap().data;
        assert_eq!(data.range(), (24000, 108000));
        assert_eq!(data.lanes[0].points[1].value, 49.1);
        assert_eq!(data.lanes[1].points[3].value, 6005.);
        if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
            assert!(
                std::process::Command::new(python)
                    .arg("tests/verify_slice.py")
                    .arg(destination)
                    .arg(file.to_string())
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }
    let ctx = Context::default();
    let mut viewer = Viewer::default();
    viewer.open(&ctx);
    request(
        viewer.state.lock().as_mut().unwrap(),
        Command::Open(rec.paths[1].clone()),
    );
    click(&mut viewer, &ctx, "Open timeline");
    wait(viewer.state.lock().as_mut().unwrap());
    click(&mut viewer, &ctx, "Step forward");
    assert_eq!(viewer.state.lock().as_ref().unwrap().selected, Some(2));
    click(&mut viewer, &ctx, "Step back");
    assert_eq!(viewer.state.lock().as_ref().unwrap().selected, Some(0));
    click(&mut viewer, &ctx, "Play");
    assert_eq!(MOCK_IO.replace(None), Some((0, 0)));
}

#[test]
fn provenance_offline_and_structured_export_preserve_event_identity() {
    use crate::{
        can_parser::CanParser,
        frame::CanFrame,
        provenance::{Change, Event, Metadata, Source},
        recording::Recorder,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut rec =
        Recorder::start(dir.path(), 0, "mf4", CanParser::new(), Default::default()).unwrap();
    for (i, kind) in [Event::Accepted, Event::Rx, Event::Unknown]
        .into_iter()
        .enumerate()
    {
        let mut f = CanFrame::new(0x123, &[42]).unwrap();
        f.set_timestamp(Some(i as u64 * 1000));
        if kind != Event::Unknown {
            f.meta = Metadata {
                event: kind,
                source: if i == 0 { Source::App } else { Source::Socket },
                change: Change::Stable,
            };
        }
        rec.record(&f, if i == 2 { "can1" } else { "can0" }, None)
            .unwrap();
    }
    rec.finish().unwrap();
    let mut viewer = open(rec.paths[0].to_str().unwrap());
    assert!(page(&viewer).notes[0].contains("can0 · bus 1 · accepted · app"));
    assert!(page(&viewer).notes[1].contains("RX · kernel"));
    request(&mut viewer, Command::Estimate(true, None));
    let size = viewer.estimate.take().unwrap();
    let path = dir.path().join("identity.csv");
    request(&mut viewer, Command::Export(path.clone()));
    let csv = std::fs::read_to_string(path).unwrap();
    assert_eq!(size.bytes, csv.len() as u64);
    assert!(csv.contains("\"can0\",\"1\",\"TX\",\"accepted\",\"app\""));
    assert!(csv.contains("\"can0\",\"1\",\"RX\",\"RX\",\"kernel\""));
    assert!(csv.contains("\"can1\",\"2\",\"unknown\",\"unknown\""));
    assert_eq!(csv.lines().count(), 4);
}

#[test]
fn filters_pages_and_exports_the_same_decoded_selection() {
    let mut viewer = open(RAW);
    let original = page(&viewer).total;
    request(&mut viewer, candump("10302:1FFFFFFF"));
    let selected = page(&viewer).total;
    assert!(selected > 0 && selected < original);
    assert!(
        page(&viewer)
            .rows
            .iter()
            .all(|r| r[2].contains("00010302#"))
    );
    viewer.start(candump("invalid:mask"));
    wait(&mut viewer);
    assert!(viewer.error && viewer.status.contains("Invalid"));
    assert_eq!(page(&viewer).total, selected);
    assert_eq!(viewer.index.filter.candump, "10302:1FFFFFFF");
    request(&mut viewer, Command::Dbc(Some(DBC.into())));
    assert_eq!(viewer.index.messages["SetComplementaryFilter"], selected);
    assert!(viewer.index.non_decoded > 0);
    assert!(viewer.index.filter.candump.is_empty());
    let mut picker = MessagePicker::for_capture(&viewer.index);
    picker.non_decoded = false;
    request(
        &mut viewer,
        Command::Filter(FilterSpec {
            messages: Some(picker.selected),
            non_decoded: picker.non_decoded,
            ..Default::default()
        }),
    );
    assert_eq!(page(&viewer).total, selected * 3);
    assert_eq!(viewer.groups()[1].records, 0);
    request(&mut viewer, Command::Estimate(false, None));
    assert!(viewer.locked());
    let estimate = viewer.estimate.take().unwrap();
    assert_eq!(estimate.rows, selected * 3);
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("filtered.csv");
    std::fs::write(&destination, "previous export").unwrap();
    request(&mut viewer, Command::Export(destination.clone()));
    let csv = std::fs::read_to_string(destination).unwrap();
    assert_eq!(csv.len() as u64, estimate.bytes);
    assert!(csv.starts_with("\"Time\",\"Name\",\"Value\"\n"));
    assert!(csv.contains("\"SetComplementaryFilter.odr\",\"11\""));
    assert!(!csv.contains("Data (hex)"));
    assert_eq!(csv.lines().count() as u64, selected * 3 + 1);
    viewer.start(Command::Export(RAW.into()));
    wait(&mut viewer);
    assert!(viewer.error && viewer.status.contains("destination"));
    for non_decoded in [false, true] {
        request(
            &mut viewer,
            Command::Filter(FilterSpec {
                messages: Some(Default::default()),
                non_decoded,
                ..Default::default()
            }),
        );
        if non_decoded {
            assert!(viewer.groups()[1].records > 0);
        } else {
            assert!(viewer.groups().iter().all(|g| g.records == 0));
            assert!(page(&viewer).rows.is_empty());
            request(&mut viewer, Command::Estimate(false, None));
            assert_eq!(viewer.estimate.take().unwrap().rows, 0);
        }
    }
}

#[test]
fn exports_signal_groups_and_retains_them_under_can_filters() {
    let mut viewer = open(SIGNALS);
    request(&mut viewer, candump("123:7FF"));
    assert_eq!(page(&viewer).total, 8200);
    assert!(page(&viewer).rows[0][2].starts_with("-40"));
    assert_eq!(page(&viewer).rows[1][1], "Motor.temperature");
    assert_eq!(page(&viewer).rows[1][2], "-1234 °C");
    assert_eq!(page(&viewer).rows[3][2], "18446744073709551615");
    assert_eq!(page(&viewer).rows[42][2], "N/A");
    request(&mut viewer, Command::Estimate(false, None));
    let size = viewer.estimate.take().unwrap();
    assert_eq!(size.rows, 8200);
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("signals.csv");
    request(&mut viewer, Command::Export(destination.clone()));
    let csv = std::fs::read_to_string(destination).unwrap();
    assert_eq!(csv.len() as u64, size.bytes);
    assert!(csv.contains("\"Motor.temperature\",\"-1234 °C\""));
    assert!(csv.contains("18446744073709551615"));
}

fn frame(viewer: &mut Viewer, ctx: &Context, events: Vec<egui::Event>) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1180., 800.),
        )),
        events,
        ..Default::default()
    };
    ctx.run(input, |ctx| viewer.show(ctx))
}

fn click(viewer: &mut Viewer, ctx: &Context, label: &str) -> egui::FullOutput {
    press(label, |events| frame(viewer, ctx, events))
}

#[test]
fn native_viewer_copies_selected_row_and_confirms_or_cancels_export() {
    let ctx = Context::default();
    let mut viewer = window(&ctx);
    click(&mut viewer, &ctx, "Raw Frame");
    let copied = {
        let state = viewer.state.lock();
        let browser = state.as_ref().unwrap();
        assert_eq!(browser.selected, Some(0));
        page(browser).rows[0].join("\t")
    };
    let output = click(&mut viewer, &ctx, "Copy row");
    assert!(
        output.platform_output.commands.iter().any(
            |command| matches!(command, egui::OutputCommand::CopyText(text) if text == &copied)
        )
    );
    click(&mut viewer, &ctx, "Next");
    {
        let mut state = viewer.state.lock();
        let browser = state.as_mut().unwrap();
        wait(browser);
        assert!(browser.selected.is_none());
        assert_eq!(page(browser).offset, 500);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("confirmed.csv");
    for label in ["Cancel", "Convert"] {
        {
            let mut state = viewer.state.lock();
            let browser = state.as_mut().unwrap();
            request(browser, Command::Estimate(false, None));
            browser.confirm = Some(PendingExport::new(
                path.clone(),
                browser.estimate.take().unwrap(),
            ));
        }
        click(&mut viewer, &ctx, label);
        let mut state = viewer.state.lock();
        let browser = state.as_mut().unwrap();
        wait(browser);
        assert!(!browser.locked() && !browser.error);
        assert_eq!(path.exists(), label == "Convert");
    }
}

#[test]
fn message_picker_uses_drafts_and_includes_non_decoded_frames() {
    let ctx = Context::default();
    let mut viewer = window(&ctx);
    request(
        viewer.state.lock().as_mut().unwrap(),
        Command::Dbc(Some(DBC.into())),
    );
    click(&mut viewer, &ctx, "Filter messages…");
    click(&mut viewer, &ctx, "Deselect all");
    assert!(
        viewer
            .state
            .lock()
            .as_ref()
            .unwrap()
            .index
            .filter
            .messages
            .is_none()
    );
    click(&mut viewer, &ctx, "Cancel");
    assert!(
        viewer
            .state
            .lock()
            .as_ref()
            .unwrap()
            .index
            .filter
            .messages
            .is_none()
    );
    click(&mut viewer, &ctx, "Filter messages…");
    click(&mut viewer, &ctx, "Deselect all");
    click(&mut viewer, &ctx, "Apply");
    {
        let mut state = viewer.state.lock();
        let browser = state.as_mut().unwrap();
        wait(browser);
        assert!(page(browser).rows.is_empty());
    }
    click(&mut viewer, &ctx, "Filter messages…");
    click(&mut viewer, &ctx, "Select all");
    click(&mut viewer, &ctx, "Apply");
    let mut state = viewer.state.lock();
    let browser = state.as_mut().unwrap();
    wait(browser);
    assert!(browser.index.filter.non_decoded);
    assert_eq!(page(browser).total, 6152);
    assert_eq!(start_time("1710000000000000000"), "2024-03-09 16:00:00 UTC");
}

fn native_frame(
    ctx: &Context,
    output: &egui::FullOutput,
    title: &str,
    close: bool,
) -> egui::FullOutput {
    native_input(ctx, output, title, close, vec![])
}

fn native_input(
    ctx: &Context,
    output: &egui::FullOutput,
    title: &str,
    close: bool,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let (&id, _) = output
        .viewport_output
        .iter()
        .find(|(_, viewport)| viewport.builder.title.as_deref() == Some(title))
        .unwrap_or_else(|| panic!("Missing native viewport {title}"));
    child_frame(ctx, output, id, events, close)
}

#[test]
fn deferred_viewer_handles_input_and_worker_replies_while_main_window_is_idle() {
    let ctx = Context::default();
    ctx.set_embed_viewports(false);
    let mut viewer = window(&ctx);
    let root = frame(&mut viewer, &ctx, vec![]);
    let draw = |events| native_input(&ctx, &root, "MF4 capture viewer", false, events);
    press("Next", draw);
    let start = Instant::now();
    loop {
        draw(vec![]);
        let state = viewer.state.lock();
        let browser = state.as_ref().unwrap();
        if browser.busy.is_none() {
            assert_eq!(page(browser).offset, 500);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::yield_now();
    }
    press("Raw Frame", draw);
    assert_eq!(viewer.state.lock().as_ref().unwrap().selected, Some(0));
}

#[test]
fn deferred_capture_and_filter_can_close_without_a_root_redraw() {
    let ctx = Context::default();
    ctx.set_embed_viewports(false);
    let mut viewer = window(&ctx);
    {
        let mut state = viewer.state.lock();
        let browser = state.as_mut().unwrap();
        request(browser, Command::Dbc(Some(DBC.into())));
        browser.picker = Some(MessagePicker::for_capture(&browser.index));
    }
    let mut live = MessagePicker::new(["Other".to_owned()], None, true);
    let root = ctx.run(egui::RawInput::default(), |ctx| {
        assert_eq!(live.show(ctx), None);
        viewer.show(ctx);
    });
    let viewer_frame = native_frame(&ctx, &root, "MF4 capture viewer", false);
    let offline_id = egui::ViewportId::from_hash_of("mf4-message-filter");
    let viewer_id = egui::ViewportId::from_hash_of("mf4-viewer");
    assert_eq!(viewer_frame.viewport_output[&offline_id].parent, viewer_id);
    native_frame(&ctx, &viewer_frame, "Filter MF4 messages", true);
    native_frame(&ctx, &root, "MF4 capture viewer", false);
    {
        let state = viewer.state.lock();
        let browser = state.as_ref().unwrap();
        assert!(browser.picker.is_none() && browser.index.filter.messages.is_none());
        assert_eq!(page(browser).total, 6152);
    }
    native_frame(&ctx, &root, "MF4 capture viewer", true);
    assert!(viewer.state.lock().is_none());
    // Closing the capture and its nested picker must leave the live filter open.
    let next = ctx.run(egui::RawInput::default(), |ctx| {
        assert_eq!(live.show(ctx), None);
        viewer.show(ctx);
    });
    assert!(!next.viewport_output.contains_key(&viewer_id));
    native_frame(&ctx, &next, "Filter live messages", true);
    assert_eq!(live.show(&ctx), Some(false));
}

#[test]
fn deferred_conversion_closes_without_replacing_an_existing_csv() {
    let ctx = Context::default();
    ctx.set_embed_viewports(false);
    let mut viewer = window(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.csv");
    std::fs::write(&path, "previous export").unwrap();
    {
        let mut state = viewer.state.lock();
        let browser = state.as_mut().unwrap();
        request(browser, Command::Estimate(false, None));
        browser.confirm = Some(PendingExport::new(
            path.clone(),
            browser.estimate.take().unwrap(),
        ));
    }
    let root = frame(&mut viewer, &ctx, vec![]);
    let child = native_frame(&ctx, &root, "MF4 capture viewer", false);
    native_frame(&ctx, &child, "Convert to CSV", true);
    native_frame(&ctx, &root, "MF4 capture viewer", false);
    assert!(!viewer.state.lock().as_ref().unwrap().locked());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "previous export");
}
