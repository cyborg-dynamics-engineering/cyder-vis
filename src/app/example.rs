//! A fixed offline snapshot. Only display buffers receive example data.
use super::*;
use crate::{
    engine::Sample,
    frame::CanFrame,
    history::History,
    provenance::{Event, Source},
};
use std::{fs, io::Write, path::Path};

// Keep the DBC beside the example so Save As can reference a stable file.
fn install_example(root: &Path) -> std::io::Result<PathBuf> {
    let folder = root.join("examples").join(crate::updates::VERSION);
    fs::create_dir_all(&folder)?;
    for (name, data) in [
        (
            "imu.dbc",
            include_bytes!("../../examples/imu.dbc").as_slice(),
        ),
        (
            "motion-dashboard.cydervis",
            include_bytes!("../../examples/imu-dashboard.cydervis").as_slice(),
        ),
    ] {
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
    Ok(folder.join("motion-dashboard.cydervis"))
}

fn axes(values: [f32; 3]) -> [u8; 6] {
    let mut bytes = [0; 6];
    for (pair, v) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(values) {
        *pair = (v.round() as i16).to_le_bytes();
    }
    bytes
}

impl App {
    pub(super) fn open_example(&mut self, ctx: &Context, root: &Path) -> Result<(), String> {
        let path = install_example(root)
            .map_err(|e| format!("Could not open the dashboard example. {e}"))?;
        self.open_project(ctx, path, None)?;
        if self.tab != Tab::Dashboard {
            // The normal project loader already shows changed or missing DBCs.
            return Ok(());
        }
        self.project.example = true;
        let mut history = History::default();
        // Twelve seconds at 50 Hz. The last sample has 10° pitch and 20° roll.
        // Keep the interface empty. The first real connection clears this preview.
        for i in 0..=600 {
            let t = (i as f32 - 600.) * 0.02;
            let pitch = 10. + 18. * (t * 1.2).sin();
            let roll = 20. * (t * 1.6).cos();
            let gyro = axes([
                650. * (t * 2.).sin(),
                480. * (t * 2.6).cos(),
                320. * (t * 4.).cos(),
            ]);
            let accel = axes([
                1250. * (t * 4.).cos(),
                1840. * (t * 3.).sin(),
                7400. + 850. * (t * 6.).sin(),
            ]);
            let mut tilt = [0; 8];
            tilt[..4].copy_from_slice(&pitch.to_le_bytes());
            tilt[4..].copy_from_slice(&roll.to_le_bytes());
            for (id, bytes) in [
                (0x80102, gyro.as_slice()),
                (0x80202, &accel),
                (0x80302, &tilt),
            ] {
                let mut frame = CanFrame::new_eff(id, bytes)?;
                frame.set_timestamp(Some(i * 20_000));
                frame.meta.event = Event::Rx;
                frame.meta.source = Source::App;
                history.push("example", frame.clone());
                frame.trace_number = history.back().map(|e| e.number);
                if i == 600 {
                    self.engine.rows.push(Sample {
                        frame: frame.clone(),
                        hz: 50.,
                    });
                }
                self.engine.plot_frames.push_back(frame);
            }
        }
        history.sync(&mut self.engine.history);
        self.engine.preview.clone_from(&self.engine.history);
        self.live.update(&mut self.engine);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::MOCK_IO;

    #[test]
    fn bundled_example_is_offline_repeatable_and_preserves_edits() {
        let root = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::new(&ctx).unwrap();
        MOCK_IO.set(Some((0, 0)));
        for _ in 0..2 {
            app.open_example(&ctx, root.path()).unwrap();
            assert!(
                app.engine.connected().is_none() && !app.engine.recording && app.project.example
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
        let installed = install_example(root.path()).unwrap();
        app.open_project(&ctx, installed, None).unwrap();
        assert!(!app.project.example);
        assert!(app.engine.rows.is_empty() && app.engine.history.is_empty());
        assert_eq!(app.live.layout().plots.len(), 8);
        let path = app.engine.dbc_path.clone().unwrap();
        fs::write(&path, b"user data").unwrap();
        assert!(app.open_example(&ctx, root.path()).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"user data");
        assert_eq!(MOCK_IO.replace(None), Some((0, 0)));
    }
}
