use super::*;
use crate::live::Live;

fn stamp(mut frame: CanFrame, us: u64) -> CanFrame {
    frame.set_timestamp(Some(us));
    frame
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
