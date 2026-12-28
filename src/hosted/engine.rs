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
    buffer: history::History,
    pub history: history::Rows,
    pub history_limit: usize,
    pub generation: u64,
    pub timeline: crate::timestamps::Timeline,
    pub recording: bool,
    pub slot: Option<u8>,
    pub device: String,
    pub commands: std::cell::RefCell<VecDeque<String>>,
    pub armed: bool,
    pub filter: TraceFilter,
    pub dbc_filter: crate::dbc_filter::DbcFilter,
    frozen: Option<Vec<Sample>>,
    times: BTreeMap<Id, VecDeque<u128>>,
    next: u64,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            history_limit: history::DEFAULT_LIMIT,
            ..Self::default()
        }
    }
    pub fn can_export(&self) -> bool {
        !self.device.is_empty() && !self.preview.is_empty()
    }
    pub fn example_visibility(&self, frame: &CanFrame) -> (bool, bool) {
        (
            self.dbc_filter.matches(frame),
            self.filter.matches(frame, "example"),
        )
    }
    pub fn interface(&self) -> &str {
        if self.online { &self.device } else { &self.bus }
    }
    pub fn connected(&self) -> Option<&str> {
        self.online.then_some(&self.device)
    }
    pub fn tx_enabled(&self) -> bool {
        self.online && self.armed
    }
    pub fn tx_stopping(&self) -> bool {
        false
    }
    pub fn is_browser(&self) -> bool {
        true
    }
    pub fn enable_web_tx(&mut self) -> Result<(), String> {
        if !self.online {
            return Err("Connect an adapter first.".into());
        }
        self.armed = true;
        self.commands.get_mut().push_back("arm".into());
        Ok(())
    }
    pub fn stop_all_tx(&mut self) {
        self.armed = false;
        self.commands.get_mut().clear();
        if self.online {
            self.commands.get_mut().push_back("stop".into());
        }
    }
    pub fn send(&self, command: crate::command::Command) -> Result<(), String> {
        use crate::command::Command;
        if !self.tx_enabled() {
            return Err("Enable TX on the selected adapter.".into());
        }
        let (key, frame, cycle) = match command {
            Command::Send(frame) => (0, frame, 0),
            Command::Schedule { key, frame, period } => (key, frame, period.as_millis()),
            Command::Cancel(key) => {
                self.commands
                    .borrow_mut()
                    .push_back(format!("cancel:{key}"));
                return Ok(());
            }
            Command::SendFd(_) => return Err("WebUSB supports Classical CAN only.".into()),
        };
        self.commands.borrow_mut().push_back(serde_json::json!({"key":key,"id":frame.id(),"extended":frame.is_extended(),"data":frame.data(),"cycle":cycle}).to_string());
        Ok(())
    }
    pub fn selection(&self) -> crate::dbc_filter::Selection {
        self.dbc_filter.selection().clone()
    }
    pub fn select_messages(
        &mut self,
        selection: crate::dbc_filter::Selection,
    ) -> Result<(), String> {
        self.dbc_filter.set_selection(selection)?;
        self.sync_trace();
        Ok(())
    }
    pub fn resize_history(&mut self, capacity: usize) {
        self.history_limit = capacity.clamp(1, history::MAX_LIMIT);
        self.sync_trace();
    }
    pub fn filter_trace(&mut self, text: &str) -> Result<(), String> {
        self.filter = TraceFilter::parse(text)?;
        self.sync_trace();
        Ok(())
    }
    fn matches(&self, e: &history::Entry) -> bool {
        self.filter.matches(e, &e.bus) && self.dbc_filter.matches(e)
    }
    pub fn sync_trace(&mut self) {
        self.history = self
            .preview
            .iter()
            .rev()
            .filter(|e| self.matches(e))
            .take(self.history_limit)
            .cloned()
            .collect();
        self.history.make_contiguous().reverse();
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
        self.device.clear();
        self.times.clear();
        self.next = 1;
        self.buffer = history::History::default();
        self.buffer.trim(history::MAX_LIMIT);
        self.generation += 1;
        self.display_paused = false;
        self.frozen = None;
        self.filter = Default::default();
        self.history_limit = history::DEFAULT_LIMIT;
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
        self.redecode();
    }
    pub fn redecode(&mut self) {
        self.dbc_filter.update_parser(&self.parser);
        self.sync_trace();
        self.calculate_timing();
        self.refresh = true;
    }
    pub fn receive(&mut self, mut frame: CanFrame) -> Result<(), String> {
        let us = frame.timestamp().unwrap_or_default();
        let id = Id::of(&frame);
        frame.trace_number = Some(self.next);
        self.next += 1;
        if self.display_paused && self.frozen.is_none() {
            self.frozen = Some(
                self.rows
                    .iter()
                    .map(|s| Sample {
                        frame: s.frame.clone(),
                        hz: s.hz,
                    })
                    .collect(),
            );
        }
        let rows = self.frozen.as_mut().unwrap_or(&mut self.rows);
        let index = match rows.binary_search_by_key(&id, |row| Id::of(&row.frame)) {
            Ok(i) => i,
            Err(i) => {
                if self.times.len() >= 8192 && !self.times.contains_key(&id) {
                    return Err("Stopped capture after 8192 distinct identifiers.".into());
                }
                rows.insert(
                    i,
                    Sample {
                        frame: frame.clone(),
                        hz: 0.,
                    },
                );
                i
            }
        };
        let row = &mut rows[index];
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
        self.buffer.push(&self.bus, frame);
        self.buffer.sync(&mut self.preview);
        if !self.display_paused
            && let Some(e) = self.preview.back()
            && self.matches(e)
        {
            self.history.push_back(e.clone());
            if self.history.len() > self.history_limit {
                self.history.pop_front();
            }
        }
        Ok(())
    }
    pub fn plot(&mut self, live: &mut Live) {
        if self.display_paused {
            return;
        }
        if let Some(rows) = self.frozen.take() {
            self.rows = rows;
            self.sync_trace();
        }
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
