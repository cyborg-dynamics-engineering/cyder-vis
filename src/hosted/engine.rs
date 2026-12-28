//! Feed the desktop display buffers from a capture or USB session. Replaying
//! never opens an adapter, even for rows marked TX in a recording.
pub use crate::sample::{Id, Sample};
use crate::{
    can_parser::CanParser,
    frame::CanFrame,
    health::Health,
    history,
    live::Live,
    timing::{Rule, Snapshot, Timing},
    trace_filter::TraceFilter,
};
use std::collections::{BTreeMap, HashSet, VecDeque};

#[derive(Default)]
pub struct Engine {
    pub parser: CanParser,
    pub rows: Vec<Sample>,
    pub plot_frames: VecDeque<CanFrame>,
    pub preview: history::Rows,
    pub receive_filter: Option<TraceFilter>,
    pub dbc_generation: u64,
    pub display_paused: bool,
    pub timing: Snapshot,
    pub last_rx: Option<u64>,
    pub health: Health,
    pub incomplete: Option<String>,
    pub message: String,
    pub bus: String,
    pub plotted: HashSet<Id>,
    pub refresh: bool,
    pub clock: Timing,
    pub online: bool,
    history: history::History,
    times: BTreeMap<Id, VecDeque<u128>>,
    next: u64,
}

impl Engine {
    pub fn interface(&self) -> &str {
        &self.bus
    }
    pub fn connected(&self) -> Option<&str> {
        self.online.then_some(&self.bus)
    }
    pub fn error(&mut self, message: impl Into<String>) {
        self.message = message.into();
    }
    pub fn clear(&mut self, id: Option<Id>) {
        self.rows
            .retain(|s| id.is_some_and(|id| Id::of(&s.frame) != id));
    }
    pub fn set_plotted(&mut self, ids: HashSet<Id>) {
        self.refresh |= !ids.is_subset(&self.plotted);
        self.plotted = ids;
    }

    pub fn set_timing(&mut self, id: Id, rule: Option<Option<Rule>>) -> Result<(), String> {
        self.clock.configure(id, rule, 0)?;
        self.calculate_timing();
        Ok(())
    }
    fn calculate_timing(&mut self) {
        self.clock.connect(&self.bus, &self.parser, 0);
        for e in &self.preview {
            self.clock.receive(e, e.timestamp().unwrap_or_default());
        }
        self.clock.advance(self.last_rx.unwrap_or_default());
        self.timing = self.clock.view.clone();
    }
    pub fn load(&mut self, bus: &str, frames: &[CanFrame]) {
        self.online = false;
        self.times.clear();
        self.next = 1;
        self.history = history::History::default();
        self.history.trim(history::MAX_LIMIT);
        self.plot_frames.clear();
        self.bus = bus.to_owned();
        let mut history = history::History::default();
        history.trim(history::MAX_LIMIT);
        let mut rows = BTreeMap::new();
        for frame in frames {
            let mut frame = frame.clone();
            let us = frame.timestamp().unwrap_or_default();
            frame.trace_number = Some(history.len() as u64 + 1);
            history.push(bus, frame.clone());
            let (times, last) = rows.entry(Id::of(&frame)).or_insert_with(|| {
                (
                    VecDeque::new(),
                    Sample {
                        frame: frame.clone(),
                        hz: 0.,
                    },
                )
            });
            last.hz = crate::frequency::update(times, last.hz, us.into());
            last.frame = frame;
        }
        self.rows = rows.into_values().map(|(_, sample)| sample).collect();
        self.preview.clear();
        history.sync(&mut self.preview);
        self.last_rx = frames.last().and_then(|f| f.timestamp());
        self.calculate_timing();
        self.refresh = true;
    }
    pub fn redecode(&mut self) {
        self.calculate_timing();
        self.refresh = true;
    }
    pub fn receive(&mut self, mut frame: CanFrame) -> Result<(), String> {
        let us = frame.timestamp().unwrap_or_default();
        let id = Id::of(&frame);
        frame.trace_number = Some(self.next);
        self.next += 1;
        let index = match self
            .rows
            .binary_search_by_key(&id, |row| Id::of(&row.frame))
        {
            Ok(i) => i,
            Err(i) => {
                if self.times.len() >= 8192 && !self.times.contains_key(&id) {
                    return Err("Stopped capture after 8192 distinct identifiers.".into());
                }
                self.rows.insert(
                    i,
                    Sample {
                        frame: frame.clone(),
                        hz: 0.,
                    },
                );
                i
            }
        };
        let row = &mut self.rows[index];
        row.hz = crate::frequency::update(self.times.entry(id).or_default(), row.hz, us.into());
        row.frame = frame.clone();
        if self.plotted.contains(&id) && !self.refresh {
            if self.plot_frames.len() == history::MAX_LIMIT {
                self.plot_frames.clear();
                self.refresh = true;
            } else {
                self.plot_frames.push_back(frame.clone());
            }
        }
        self.clock.receive(&frame, us);
        self.last_rx = Some(us);
        self.history.push(&self.bus, frame);
        self.history.sync(&mut self.preview);
        Ok(())
    }
    pub fn plot(&mut self, live: &mut Live) {
        if self.online {
            self.clock.advance(self.last_rx.unwrap_or_default());
            self.timing = self.clock.view.clone();
        }
        if !self.refresh && (self.online || !self.plot_frames.is_empty()) {
            live.update(self);
        }
        if !self.refresh {
            return;
        }
        // A newly added chart should show history, including earlier samples
        // with the same CAN ID as a chart that is already visible.
        live.reset_samples();
        self.plot_frames.clear();
        self.plot_frames.extend(
            self.preview
                .iter()
                .filter(|e| self.plotted.contains(&Id::of(e)))
                .map(|e| e.frame.clone()),
        );
        live.update(self);
        self.refresh = false;
    }
}
