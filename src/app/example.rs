//! The built-in demonstration and fixed snapshot never open a CAN bus.
use super::*;
use crate::motion;
use std::{fs, io::Write, path::Path};

// Keep the DBC beside the example so Save As can reference a stable file.
fn install_example(root: &Path, running: bool) -> std::io::Result<PathBuf> {
    let folder = root.join("examples").join(crate::updates::VERSION);
    fs::create_dir_all(&folder)?;
    let (dbc, project) = if running {
        (
            (
                "vehicle.dbc",
                include_bytes!("../../examples/vehicle.dbc").as_slice(),
            ),
            (
                "vehicle.cydervis",
                include_bytes!("../../examples/vehicle.cydervis").as_slice(),
            ),
        )
    } else {
        (
            (
                "imu.dbc",
                include_bytes!("../../examples/imu.dbc").as_slice(),
            ),
            (
                "motion-dashboard.cydervis",
                include_bytes!("../../examples/imu-dashboard.cydervis").as_slice(),
            ),
        )
    };
    for (name, data) in [dbc, project] {
        let path = folder.join(name);
        let mut file = tempfile::NamedTempFile::new_in(&folder)?;
        file.write_all(data)?;
        if let Err(e) = file.persist_noclobber(&path) {
            if e.error.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(e.error);
            }
            let meta = fs::symlink_metadata(&path)?;
            if !meta.is_file() || meta.len() != data.len() as u64 || fs::read(&path)? != data {
                return Err(std::io::Error::other(format!(
                    "An edited example exists at {}. Move it to keep your changes and try again.",
                    path.display()
                )));
            }
        }
    }
    Ok(folder.join(project.0))
}

impl App {
    pub(super) fn stop_demonstration(&mut self) {
        self.project.example = None;
        self.engine.reset_display();
        self.engine.generation += 1;
        self.live.reset_samples();
        self.trace.table = trace::Table::new();
    }

    pub(super) fn open_example(
        &mut self,
        ctx: &Context,
        root: &Path,
        running: bool,
    ) -> Result<(), String> {
        let path = install_example(root, running)
            .map_err(|e| format!("Could not open the dashboard example. {e}"))?;
        self.open_project(ctx, path, None)?;
        if self.tab != Tab::Dashboard {
            // The normal project loader already shows changed or missing DBCs.
            return Ok(());
        }
        self.project.example = Some(motion::Demo::start(&mut self.engine, running)?);
        self.live.update(&mut self.engine);
        Ok(())
    }

    pub(super) fn advance_example(&mut self, ctx: &Context) {
        if !self.engine.interface().is_empty() {
            self.project.example = None;
            return;
        }
        if let Some(example) = &mut self.project.example {
            if let Err(message) = example.advance(ctx.input(|i| i.time), &mut self.engine) {
                self.engine.error(message);
                self.project.example = None;
            } else if example.running() && !self.engine.display_paused {
                ctx.request_repaint_after(motion::REPAINT);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::MOCK_IO;

    #[test]
    fn vehicle_stream_updates_plots_and_trace_without_hardware() {
        let root = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::new(&ctx).unwrap();
        MOCK_IO.set(Some((0, 0)));
        app.open_example(&ctx, root.path(), true).unwrap();
        assert_eq!(app.live.layout().additional_dashboards.len(), 2);
        let demo = app.project.example.as_mut().unwrap();
        let engine = &mut app.engine;
        assert!(engine.connected().is_none() && !engine.recording);
        assert_eq!(engine.history.len(), 2888);
        assert_eq!(engine.rows.len(), 8);
        let gps = engine.rows[3].frame.data().to_vec();
        demo.advance(0., engine).unwrap();
        for tick in 1..=10 {
            demo.advance(tick as f64 / 10., engine).unwrap();
        }
        assert_eq!(engine.history.len(), 3128);
        assert_ne!(gps, engine.rows[3].frame.data());
        assert_eq!(engine.rows[0].hz, 50.);
        assert_eq!(engine.rows[4].hz, 10.);
        assert_eq!(engine.last_rx, Some(13_000_000));
        assert!(!engine.plot_frames.is_empty());
        engine.display_paused = true;
        demo.advance(300., engine).unwrap();
        engine.display_paused = false;
        demo.advance(301., engine).unwrap();
        assert_eq!(engine.last_rx, Some(13_000_000));
        engine.resize_history(30);
        engine.filter_trace("200").unwrap();
        demo.advance(1000., engine).unwrap();
        assert_eq!(engine.last_rx, Some(13_240_000));
        assert!(engine.history.len() <= 30 && engine.preview.len() <= 30);
        assert!(engine.history.iter().all(|row| row.id() == 0x200));
        assert_eq!(MOCK_IO.replace(None), Some((0, 0)));
    }

    #[test]
    fn bundled_example_is_offline_repeatable_and_preserves_edits() {
        let root = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::new(&ctx).unwrap();
        MOCK_IO.set(Some((0, 0)));
        for _ in 0..2 {
            app.open_example(&ctx, root.path(), false).unwrap();
            assert!(
                app.engine.connected().is_none()
                    && !app.engine.recording
                    && app.project.example.is_some()
            );
            assert_eq!(app.engine.history.len(), 1803);
            assert_eq!(app.engine.rows.len(), 3);
            assert_eq!(app.live.layout().plots.len(), 8);
            let last = &app.engine.rows[2].frame;
            let parser = &app.engine.parser;
            let signals = parser.signals(last).unwrap();
            for (_, s) in signals.iter() {
                let expected = if s.name == "pitch" { 10. } else { 20. };
                assert_eq!(
                    parser.value(signals.message, s, last.data()),
                    Some(expected)
                );
            }
        }
        let installed = install_example(root.path(), false).unwrap();
        app.open_project(&ctx, installed, None).unwrap();
        assert!(app.project.example.is_none());
        assert!(app.engine.rows.is_empty() && app.engine.history.is_empty());
        assert_eq!(app.live.layout().plots.len(), 8);
        let path = app.engine.dbc_path.clone().unwrap();
        fs::write(&path, b"user data").unwrap();
        assert!(app.open_example(&ctx, root.path(), false).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"user data");
        assert_eq!(MOCK_IO.replace(None), Some((0, 0)));
    }
}
