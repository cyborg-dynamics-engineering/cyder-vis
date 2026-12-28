//! Display-only vehicle telemetry and a fixed IMU snapshot. No adapter, transport, recorder or TX queue is involved.
mod vehicle;
use crate::{
    engine::{Engine, Id, Sample},
    frame::CanFrame,
    history::History,
    provenance::{Event, Source},
};
use std::time::Duration;
use vehicle::Vehicle;

const PERIOD_US: u64 = 20_000;
const SEED: u64 = 600;
pub const REPAINT: Duration = Duration::from_micros(PERIOD_US);

fn axes(values: [f32; 3]) -> [u8; 6] {
    let mut bytes = [0; 6];
    for (pair, v) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(values) {
        *pair = (v.round() as i16).to_le_bytes();
    }
    bytes
}

pub struct Demo {
    vehicle: Option<Vehicle>,
    history: History,
    next: u64,
    last: Option<f64>,
    remainder: f64,
}

impl Demo {
    pub fn start(engine: &mut Engine, running: bool) -> Result<Self, String> {
        let mut demo = Self {
            vehicle: running.then(Vehicle::default),
            history: History::default(),
            next: 0,
            last: None,
            remainder: 0.,
        };
        // Seed the plots with twelve seconds. The snapshot used by the guides
        // stops here. The live example continues the same waveform at 50 Hz.
        demo.generate(engine, SEED + 1)?;
        Ok(demo)
    }

    pub fn running(&self) -> bool {
        self.vehicle.is_some()
    }

    pub fn controls(&mut self, ui: &mut egui::Ui, paused: bool) {
        if let Some(vehicle) = &mut self.vehicle {
            vehicle.controls(ui, paused);
        }
    }

    pub fn advance(&mut self, now: f64, engine: &mut Engine) -> Result<(), String> {
        if !self.running() || engine.display_paused {
            self.last = None;
            return Ok(());
        }
        let Some(previous) = self.last.replace(now) else {
            return Ok(());
        };
        // Use elapsed time, not the display refresh rate. A suspended browser
        // resumes near its last sample without replaying hours of frames.
        self.remainder += (now - previous).clamp(0., 0.25) * 1_000_000.;
        let due = (self.remainder.round() as u64) / PERIOD_US;
        self.remainder -= (due * PERIOD_US) as f64;
        if due > 0 {
            self.generate(engine, due)?;
        }
        Ok(())
    }

    fn generate(&mut self, engine: &mut Engine, count: u64) -> Result<(), String> {
        self.history.trim(engine.history_limit);
        let mut samples = Vec::with_capacity(8);
        for _ in 0..count {
            let us = self.next * PERIOD_US;
            let t = (self.next as f64 - SEED as f64) * 0.02;
            let pitch = (10. + 18. * (t * 1.2).sin()) as f32;
            let roll = (20. * (t * 1.6).cos()) as f32;
            let gyro = axes([
                650. * (t * 2.).sin() as f32,
                480. * (t * 2.6).cos() as f32,
                320. * (t * 4.).cos() as f32,
            ]);
            let accel = axes([
                1250. * (t * 4.).cos() as f32,
                1840. * (t * 3.).sin() as f32,
                7400. + 850. * (t * 6.).sin() as f32,
            ]);
            let mut tilt = [0; 8];
            tilt[..4].copy_from_slice(&pitch.to_le_bytes());
            tilt[4..].copy_from_slice(&roll.to_le_bytes());
            for (id, bytes) in [
                (0x80102, gyro.as_slice()),
                (0x80202, &accel),
                (0x80302, &tilt),
            ] {
                samples.push(CanFrame::new_eff(id, bytes)?);
            }
            if let Some(vehicle) = &mut self.vehicle {
                vehicle.step(t, self.next.is_multiple_of(5), &mut samples)?;
            }
            for mut frame in samples.drain(..) {
                frame.set_timestamp(Some(us));
                frame.meta.event = Event::Rx;
                frame.meta.source = Source::App;
                self.history.push("example", frame.clone());
                let entry = self.history.back().unwrap();
                let (visible, trace) = engine.example_visibility(&frame);
                if !visible {
                    continue;
                }
                if trace {
                    frame.trace_number = Some(entry.number);
                    engine.history.push_back(entry.clone());
                    if engine.history.len() > engine.history_limit {
                        engine.history.pop_front();
                    }
                }
                engine.plot_frames.push_back(frame.clone());
                let id = Id::of(&frame);
                let hz = if (0x201..=0x204).contains(&id.0) {
                    10.
                } else {
                    50.
                };
                let sample = Sample { frame, hz };
                match engine.rows.binary_search_by_key(&id, |s| Id::of(&s.frame)) {
                    Ok(i) => engine.rows[i] = sample,
                    Err(i) => engine.rows.insert(i, sample),
                }
            }
            engine.last_rx = Some(us);
            self.next += 1;
        }
        self.history.sync(&mut engine.preview);
        Ok(())
    }
}
