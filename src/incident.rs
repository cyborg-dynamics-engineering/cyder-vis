//! Bounded raw history and one streaming MF4 writer per incident. All
//! decisions are made in arrival order, independent of the display snapshot.
use crate::{
    can_parser::CanParser,
    engine::Id,
    frame::CanFrame,
    health::Health,
    recording::Recorder,
    timestamps::Origin,
    timing::{Change, Snapshot},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_NOTES: usize = 256;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Level {
    pub id: Id,
    pub signal: String,
    pub limit: f64,
    pub hysteresis: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub pre_ms: u64,
    pub post_ms: u64,
    pub capacity: usize,
    pub keep: usize,
    pub rearm: bool,
    pub heartbeat: Option<Id>,
    pub level: Option<Level>,
    pub bus_changes: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pre_ms: 10_000,
            post_ms: 5_000,
            capacity: 50_000,
            keep: 10,
            rearm: true,
            heartbeat: None,
            level: None,
            bus_changes: false,
        }
    }
}

impl Config {
    pub fn validate_bounds(&self) -> Result<(), String> {
        if self.pre_ms > 3_600_000
            || !(1..=3_600_000).contains(&self.post_ms)
            || !(1..=2_000_000).contains(&self.capacity)
            || !(1..=1_000).contains(&self.keep)
        {
            return Err("Choose up to one hour per interval, 1–2,000,000 history frames and 1–1,000 retained clips.".into());
        }
        if self
            .heartbeat
            .into_iter()
            .chain(self.level.as_ref().map(|l| l.id))
            .any(|id| id.0 > if id.1 { 0x1fff_ffff } else { 0x7ff })
        {
            return Err("Trigger ID exceeds its frame format.".into());
        }
        if let Some(level) = &self.level
            && (!level.limit.is_finite() || !level.hysteresis.is_finite() || level.hysteresis <= 0.)
        {
            return Err("Enter a finite threshold and positive hysteresis.".into());
        }
        Ok(())
    }
    pub fn validate(&self, parser: &CanParser, timing: &Snapshot) -> Result<(), String> {
        self.validate_bounds()?;
        if let Some(id) = self.heartbeat
            && timing.rows.get(&id).and_then(|s| s.rule).is_none()
        {
            return Err("Set an expected period for the heartbeat ID in Timing first.".into());
        }
        if let Some(level) = &self.level {
            let raw = level.id.0 | if level.id.1 { 1 << 31 } else { 0 };
            if !parser.dbc().is_some_and(|dbc| {
                dbc.messages
                    .iter()
                    .any(|m| m.id.raw() == raw && m.signals.iter().any(|s| s.name == level.signal))
            }) {
                return Err(
                    "Choose a signal in the loaded DBC for that ID and frame format.".into(),
                );
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Marker {
    pub time_us: i128,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub interface: String,
    pub epoch_ns: u64,
    pub start_us: i128,
    pub end_us: i128,
    pub markers: Vec<Marker>,
    pub gaps: Vec<Marker>,
    pub reduced_history: bool,
    pub short_post: bool,
    pub complete: bool,
    pub frames: u64,
    pub omitted_notes: u64,
}

impl Info {
    pub fn read(path: &Path) -> Option<Self> {
        let mut bytes = Vec::new();
        File::open(path.with_extension("trigger.json"))
            .ok()?
            .take(1_048_576)
            .read_to_end(&mut bytes)
            .ok()?;
        serde_json::from_slice(&bytes).ok()
    }
    fn note(&mut self, marker: Marker, gap: bool) {
        let target = if gap {
            &mut self.gaps
        } else {
            &mut self.markers
        };
        if target.len() < MAX_NOTES {
            target.push(marker)
        } else {
            self.omitted_notes += 1;
        }
    }
}

struct Clip {
    recorder: Recorder,
    log: File,
    deadline: u64,
    info: Info,
}

impl Clip {
    fn save_info(&mut self) -> Result<(), String> {
        use std::io::Seek;
        let bytes = serde_json::to_vec_pretty(&self.info).map_err(|e| e.to_string())?;
        self.log
            .rewind()
            .and_then(|_| self.log.write_all(&bytes))
            .and_then(|_| self.log.set_len(bytes.len() as u64))
            .and_then(|_| self.log.flush())
            .map_err(|e| format!("Cannot save incident metadata: {e}"))
    }
    fn append(&mut self, frame: &CanFrame) -> Result<(), String> {
        self.recorder.record(frame, &self.info.interface, None)?;
        self.info.frames += 1;
        Ok(())
    }
}

#[derive(Default, Clone)]
pub struct State {
    pub armed: bool,
    pub capturing: bool,
    pub retained: usize,
    pub path: Option<PathBuf>,
    pub warning: Option<String>,
}

#[derive(Default)]
pub struct Incidents {
    pub state: State,
    active: Option<Armed>,
}

pub struct Arm {
    pub config: Config,
    pub directory: PathBuf,
    pub interface: String,
    pub origin: Origin,
    pub parser: CanParser,
}

struct Armed {
    protected: bool,
    setup: Arm,
    since: u64,
    ring: VecDeque<(u64, CanFrame)>,
    gaps: VecDeque<(u64, String)>,
    clip: Option<Clip>,
    files: VecDeque<PathBuf>,
    previous: Health,
    events: u64,
    high: bool,
}

impl Incidents {
    pub fn protect(&mut self) {
        if let Some(active) = &mut self.active {
            active.protected = true;
        }
    }
    pub fn heartbeat(&self) -> Option<Id> {
        self.active.as_ref()?.setup.config.heartbeat
    }
    pub fn arm(
        &mut self,
        setup: Arm,
        now: u64,
        health: Health,
        timing: &Snapshot,
    ) -> Result<(), String> {
        if self.active.is_some() {
            return Err("Disarm the current trigger first.".into());
        }
        setup.config.validate(&setup.parser, timing)?;
        if !setup.directory.is_dir() {
            return Err("Choose an existing recording folder.".into());
        }
        let mut active = Armed {
            protected: false,
            setup,
            since: now,
            ring: VecDeque::new(),
            gaps: VecDeque::new(),
            clip: None,
            files: VecDeque::new(),
            previous: health,
            events: timing.event_count,
            high: false,
        };
        if health.latest.bus_down() {
            active.gap(now, "Bus unavailable at arming".into());
        }
        self.active = Some(active);
        self.state = State {
            armed: true,
            ..Default::default()
        };
        Ok(())
    }
    pub fn update(
        &mut self,
        now: u64,
        health: Health,
        timing: &Snapshot,
        frame: Option<&CanFrame>,
        manual: bool,
    ) -> Result<(), String> {
        let Some(active) = self.active.as_mut() else {
            return Ok(());
        };
        let result = active.update(now, health, timing, frame, manual, &mut self.state);
        if let Err(reason) = result {
            let error = format!("Triggered recording stopped: {reason}");
            self.state.warning = Some(error.clone());
            self.active = None;
            self.state.armed = false;
            self.state.capturing = false;
            return Err(error);
        }
        if !self.state.armed {
            self.active = None;
        }
        Ok(())
    }
    pub fn stop(&mut self, now: u64) -> Result<(), String> {
        self.state.armed = false;
        self.state.capturing = false;
        if let Some(mut active) = self.active.take()
            && let Err(e) = active.finish(now, &mut self.state)
        {
            self.state.warning = Some(e.clone());
            return Err(e);
        }
        Ok(())
    }
}

impl Armed {
    fn gap(&mut self, now: u64, reason: String) {
        if self.gaps.len() == MAX_NOTES
            && let Some((at, _)) = self.gaps.pop_front()
        {
            self.since = self.since.max(at.saturating_add(1));
        }
        if let Some(clip) = &mut self.clip {
            clip.info.note(
                Marker {
                    time_us: self.setup.origin.timestamp_us(now),
                    reason: reason.clone(),
                },
                true,
            );
        }
        self.gaps.push_back((now, reason));
    }

    fn rotate(&mut self) -> Result<(), String> {
        // Only paths allocated by this arm operation are candidates for rotation.
        while self.files.len() >= self.setup.config.keep {
            let old = self.files.pop_front().unwrap();
            for path in [old.with_extension("trigger.json"), old] {
                if let Err(e) = fs::remove_file(&path)
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    return Err(format!("Cannot rotate {}: {e}", path.display()));
                }
            }
        }
        Ok(())
    }

    fn mark(&mut self, at: u64, reason: String, state: &mut State) -> Result<(), String> {
        let origin = self.setup.origin;
        let marker = Marker {
            time_us: origin.timestamp_us(at),
            reason,
        };
        if let Some(clip) = &mut self.clip {
            clip.info.note(marker, false);
            return Ok(());
        }
        if !self.protected {
            self.rotate()?;
        }
        let config = &self.setup.config;
        let pre = config.pre_ms * 1000;
        let from = at.saturating_sub(pre);
        let deadline = at.saturating_add(config.post_ms * 1000);
        let recorder = Recorder::start(
            &self.setup.directory,
            0,
            "mf4",
            CanParser::default(),
            origin,
        )?;
        let path = recorder.paths[0].clone();
        let log =
            File::create_new(path.with_extension("trigger.json")).map_err(|e| e.to_string())?;
        let mut clip = Clip {
            recorder,
            log,
            deadline,
            info: Info {
                interface: self.setup.interface.clone(),
                epoch_ns: origin.epoch_ns,
                start_us: origin.timestamp_us(from),
                end_us: origin.timestamp_us(deadline),
                markers: vec![marker],
                gaps: self
                    .gaps
                    .iter()
                    .filter(|(t, _)| *t >= from && *t < deadline)
                    .map(|(t, reason)| Marker {
                        time_us: origin.timestamp_us(*t),
                        reason: reason.clone(),
                    })
                    .collect(),
                reduced_history: at.saturating_sub(self.since) < pre,
                short_post: false,
                complete: false,
                frames: 0,
                omitted_notes: 0,
            },
        };
        if self.previous.latest.bus_down() && clip.info.gaps.is_empty() {
            clip.info.note(
                Marker {
                    time_us: clip.info.start_us,
                    reason: "Bus unavailable at start of window".into(),
                },
                true,
            );
        }
        clip.save_info()?;
        for (t, frame) in &self.ring {
            if *t >= from && *t < deadline {
                clip.append(frame)?;
            }
        }
        state.capturing = true;
        state.path = Some(path.clone());
        state.warning = clip
            .info
            .reduced_history
            .then(|| "Reduced pre-trigger history".to_owned());
        if !self.protected {
            self.files.push_back(path);
        }
        self.clip = Some(clip);
        Ok(())
    }

    fn finish(&mut self, now: u64, state: &mut State) -> Result<(), String> {
        if let Some(mut clip) = self.clip.take() {
            clip.recorder.finish()?;
            if now < clip.deadline {
                clip.info.short_post = true;
                clip.info.end_us = self.setup.origin.timestamp_us(now);
            }
            clip.info.complete = true;
            clip.save_info()?;
            state.capturing = false;
            state.armed &= self.setup.config.rearm;
        }
        Ok(())
    }

    fn threshold(&mut self, frame: &CanFrame) -> Option<String> {
        if !matches!(
            frame.meta.event,
            crate::provenance::Event::Rx | crate::provenance::Event::Unknown
        ) {
            return None;
        }
        let level = self.setup.config.level.as_ref()?;
        if Id::of(frame) != level.id {
            return None;
        }
        let active = self.setup.parser.signals(frame)?;
        let (_, signal) = active.iter().find(|(_, s)| s.name == level.signal)?;
        let value = self
            .setup
            .parser
            .value(active.message, signal, frame.data())?;
        if self.high {
            if value <= level.limit - level.hysteresis {
                self.high = false;
            }
        } else if value >= level.limit {
            self.high = true;
            return Some(format!(
                "{} {} reached {} (limit {})",
                level.id.text(true),
                level.signal,
                value,
                level.limit
            ));
        }
        None
    }

    fn update(
        &mut self,
        now: u64,
        health: Health,
        timing: &Snapshot,
        frame: Option<&CanFrame>,
        manual: bool,
        state: &mut State,
    ) -> Result<(), String> {
        // A timer wakeup can cross both the heartbeat and clip deadlines.
        // Process the actual event times before advancing to the wakeup.
        if timing.event_count != self.events {
            let pending = timing.event_count.saturating_sub(self.events) as usize;
            self.events = timing.event_count;
            for event in timing
                .events
                .iter()
                .skip(timing.events.len().saturating_sub(pending))
            {
                if self.setup.config.heartbeat == Some(event.id) {
                    if self.clip.as_ref().is_some_and(|c| event.at >= c.deadline) {
                        self.finish(event.at, state)?;
                        if !state.armed {
                            return Ok(());
                        }
                    }
                    let reason = format!("Heartbeat {} {:?}", event.id.text(true), event.change);
                    if event.change == Change::Timeout {
                        self.mark(event.at, reason, state)?;
                    } else if let Some(c) = &mut self.clip {
                        c.info.note(
                            Marker {
                                time_us: self.setup.origin.timestamp_us(event.at),
                                reason,
                            },
                            false,
                        );
                    }
                }
            }
        }
        if self.clip.as_ref().is_some_and(|c| now >= c.deadline) {
            self.finish(now, state)?;
            if !state.armed {
                return Ok(());
            }
        }
        if health.lost() > self.previous.lost() {
            self.gap(
                now,
                format!(
                    "{} service drops, {} local drops",
                    health
                        .service_lost
                        .saturating_sub(self.previous.service_lost),
                    health.local_lost.saturating_sub(self.previous.local_lost)
                ),
            );
        }
        let bus = health.latest.bus;
        if bus != self.previous.latest.bus {
            let reason = format!(
                "Bus {} → {}",
                self.previous.latest.bus.unwrap_or("unknown"),
                bus.unwrap_or("unknown")
            );
            if health.latest.bus_down() || self.previous.latest.bus_down() {
                self.gap(now, reason.clone());
            }
            if self.setup.config.bus_changes && bus.is_some() && self.previous.latest.bus.is_some()
            {
                self.mark(now, reason, state)?;
            }
        }
        self.previous = health;
        if manual {
            self.mark(now, "Manual marker".into(), state)?;
        }
        if let Some(frame) = frame
            && let Some(reason) = self.threshold(frame)
        {
            self.mark(now, reason, state)?;
        }
        if let Some(clip) = &mut self.clip {
            if now >= clip.deadline {
                self.finish(now, state)?;
            } else if let Some(frame) = frame {
                clip.append(frame)?;
            } else {
                clip.recorder.flush_if_due()?;
            }
        }
        let cutoff = now.saturating_sub(self.setup.config.pre_ms * 1000);
        while self.ring.front().is_some_and(|(t, _)| *t < cutoff) {
            self.ring.pop_front();
        }
        while self.gaps.front().is_some_and(|(t, _)| *t < cutoff) {
            self.gaps.pop_front();
        }
        if let Some(frame) = frame {
            if self.ring.len() == self.setup.config.capacity
                && let Some((oldest, _)) = self.ring.pop_front()
            {
                self.since = self.since.max(oldest.saturating_add(1));
            }
            self.ring.push_back((now, frame.clone()));
        }
        state.retained = self.ring.len();
        Ok(())
    }
}
