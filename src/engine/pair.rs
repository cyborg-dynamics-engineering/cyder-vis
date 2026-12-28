//! Each tap belongs to a different capture lock and a separate source clock.
//! The joined writer has no TX handle and never acquires a capture lock.
use super::*;
use crate::incident::{Info, Marker};
use std::fs::File;

struct Joined {
    writer: Option<Recorder>,
    log: File,
    info: Info,
    warning: Option<String>,
}
impl Joined {
    fn save(&mut self) -> Result<(), String> {
        use std::io::{Seek, Write};
        let bytes = serde_json::to_vec_pretty(&self.info).map_err(|e| e.to_string())?;
        self.log
            .rewind()
            .and_then(|_| self.log.write_all(&bytes))
            .and_then(|_| self.log.set_len(bytes.len() as u64))
            .and_then(|_| self.log.flush())
            .map_err(|e| e.to_string())
    }
    fn note(&mut self, time_us: u64, reason: String, gap: bool) {
        let notes = if gap {
            &mut self.info.gaps
        } else {
            &mut self.info.markers
        };
        if notes.len() < 256 {
            notes.push(Marker {
                time_us: time_us.into(),
                reason,
            });
        } else {
            self.info.omitted_notes += 1;
        }
        if let Err(e) = self.save() {
            self.warning = Some(e);
        }
    }
    fn finish(&mut self, us: u64) -> Result<(), String> {
        if let Some(mut writer) = self.writer.take() {
            writer.finish()?;
        }
        self.info.end_us = us.into();
        self.info.complete = self.warning.is_none();
        self.save()?;
        if let Some(e) = self.warning.take() {
            return Err(e);
        }
        Ok(())
    }
}
pub(super) struct Tap {
    pub(super) slot: u8,
    joined: Arc<Mutex<Joined>>,
    restart: bool,
    start: Instant,
    pub(super) name: String,
}
impl Tap {
    pub(super) fn reconnect(&mut self) {
        self.restart = true;
        self.note("reconnected · new clock anchor", true);
    }
    pub(super) fn note(&mut self, text: &str, gap: bool) {
        let now = self.start.elapsed().as_micros() as u64;
        self.joined
            .lock()
            .unwrap()
            .note(now, format!("Bus {} · {text}", self.slot), gap);
    }
    pub(super) fn record(&mut self, name: &str, frame: &CanFrame) -> Result<(), String> {
        let mut joined = self.joined.lock().unwrap();
        let Some(writer) = &mut joined.writer else {
            return Ok(());
        };
        let mut data = frame.clone();
        if self.restart {
            data.meta.change = Change::Reset;
            self.restart = false;
        }
        writer.bind_bus(name, self.slot);
        if let Err(e) = writer.record(&data, name, None) {
            joined.warning = Some(e.clone());
            joined.writer = None;
            return Err(format!("Joined recording failed: {e}"));
        }
        joined.info.frames += 1;
        Ok(())
    }
}

impl Engine {
    /// Rejoin two offline snapshots on the same clock, with no transmit target.
    pub(crate) fn restore_pair(&mut self, other: &mut Self, slot: u8) {
        debug_assert!(self.connected().is_none() && other.connected().is_none());
        other.web_tx = self.web_tx.as_ref().map(|_| WebTx::default());
        other.start = self.start;
        let epoch = other.timeline.epoch;
        other.timeline = self.timeline;
        other.timeline.epoch = epoch;
        self.slot = Some(slot);
        other.slot = Some(3 - slot);
        self.tx_target = None;
        other.tx_target = None;
        self.update_peer(other);
        other.update_peer(self);
    }
    pub fn dual_engine(&mut self) -> Result<Self, String> {
        if self.slot.is_some() || self.pending_map.is_some() {
            return Err("Finish the current bus setup first.".into());
        }
        let mut other = Self::new().map_err(|e| e.to_string())?;
        other.web_tx = self.web_tx.as_ref().map(|_| WebTx::default());
        other.start = self.start;
        other.timeline = self.timeline;
        let slot = self.databases.draft.active;
        let mut map = self.databases.clone();
        map.draft.active = 3 - slot;
        other.apply_map(map)?;
        self.stop_all_tx();
        self.slot = Some(slot);
        other.slot = Some(3 - slot);
        self.tx_target = None;
        self.update_peer(&other);
        other.update_peer(self);
        Ok(other)
    }
    pub fn update_peer(&mut self, peer: &Self) {
        self.peer_name = peer.connected().map(str::to_owned);
    }
    pub fn leave_dual(&mut self) {
        self.stop_all_tx();
        self.slot = None;
        self.tx_target = None;
        self.peer_name = None;
    }
    pub fn permit_tx(&mut self, other: &Self) -> Result<(), String> {
        if self.slot.is_none()
            || self.slot == other.slot
            || other.slot.is_none()
            || self.connected().is_none()
            || self.tx_stopping()
            || other.tx_stopping()
            || other.tx_target.is_some()
        {
            return Err("Select one connected bus and wait for Stop All TX.".into());
        }
        self.select_tx()
    }
    pub fn enable_web_tx(&mut self) -> Result<(), String> {
        if !self.is_browser() || self.slot.is_some() {
            return Err("Select the target bus first.".into());
        }
        self.select_tx()
    }
    fn select_tx(&mut self) -> Result<(), String> {
        if self.connected().is_none() || self.tx_stopping() || self.tx_target.is_some() {
            return Err("Connect and wait for Stop All TX before enabling TX.".into());
        }
        self.tx_target = Some(self.generation);
        if let Some(tx) = &self.web_tx {
            tx.arm();
        }
        Ok(())
    }
    pub fn tx_enabled(&self) -> bool {
        self.connected().is_some()
            && !self.tx_stopping()
            && self.web_tx.as_ref().is_none_or(WebTx::allowed)
            && ((self.slot.is_none() && !self.is_browser())
                || self.tx_target == Some(self.generation))
    }
    pub fn start_pair(&self, peer: &Self, directory: &Path) -> Result<PathBuf, String> {
        let names = (
            self.connected().ok_or("Connect both buses first.")?,
            peer.connected().ok_or("Connect both buses first.")?,
        );
        if names.0 == names.1 || self.start != peer.start {
            return Err("Use two distinct interfaces with a common host origin.".into());
        }
        let slots = (
            self.slot.ok_or("Enable two buses first.")?,
            peer.slot.ok_or("Enable two buses first.")?,
        );
        if slots.0 == slots.1 {
            return Err("Select distinct bus slots.".into());
        }
        let mut a = self.capture.lock().unwrap();
        let mut b = peer.capture.lock().unwrap();
        if a.tap.is_some() || b.tap.is_some() {
            return Err("Already recording both buses.".into());
        }
        let mut timeline = self.timeline;
        timeline.epoch = Epoch::Application;
        let origin = timeline.origin();
        let writer = Recorder::start(directory, 0, "mf4", CanParser::default(), origin)?;
        let path = writer.paths[0].clone();
        let log =
            File::create_new(path.with_extension("trigger.json")).map_err(|e| e.to_string())?;
        let now = self.start.elapsed().as_micros() as u64;
        let info = Info {
            interface: "Two buses · uncalibrated".into(),
            epoch_ns: origin.epoch_ns,
            start_us: now.into(),
            end_us: now.into(),
            markers: Vec::new(),
            gaps: Vec::new(),
            complete: false,
            reduced_history: false,
            short_post: false,
            omitted_notes: 0,
            frames: 0,
        };
        let mut joined = Joined {
            writer: Some(writer),
            log,
            info,
            warning: None,
        };
        joined.save()?;
        joined.note(now,format!("Bus {} {} · Bus {} {} · first source stamp aligned to host arrival independently · uncalibrated",slots.0,names.0,slots.1,names.1),false);
        let joined = Arc::new(Mutex::new(joined));
        a.tap = Some(Tap {
            slot: slots.0,
            joined: joined.clone(),
            restart: false,
            start: self.start,
            name: names.0.into(),
        });
        b.tap = Some(Tap {
            slot: slots.1,
            joined,
            restart: false,
            start: self.start,
            name: names.1.into(),
        });
        Ok(path)
    }
    pub fn stop_pair(&self, peer: &Self) -> Result<(), String> {
        let mut a = self.capture.lock().unwrap();
        let mut b = peer.capture.lock().unwrap();
        let tap = a.tap.take();
        b.tap = None;
        if let Some(tap) = tap {
            tap.joined
                .lock()
                .unwrap()
                .finish(self.start.elapsed().as_micros() as u64)?;
        }
        Ok(())
    }
}
