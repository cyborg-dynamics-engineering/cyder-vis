//! Rebuild the desktop display buffers from a local capture. Replaying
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
}

impl Engine {
    pub fn interface(&self) -> &str {
        &self.bus
    }
    pub fn connected(&self) -> Option<&str> {
        None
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
    pub fn plot(&mut self, live: &mut Live) {
        if !self.refresh {
            return;
        }
        // A newly added chart should show history, including earlier samples
        // with the same CAN ID as a chart that is already visible.
        live.reset_samples();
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
