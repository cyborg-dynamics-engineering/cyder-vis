//! Per-capture input accounting. Policy changes and frames are serialized by
//! the same capture lock, so a filter boundary is exact even for reordered stamps.
use super::Recorder;
use crate::{dbc_filter::Selection, trace_filter::TraceFilter};
use crosscan::can::CanFrame;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    FollowFilters,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Record all",
            Self::FollowFilters => "Follow filters",
        }
    }
}

pub struct Session {
    recorder: Recorder,
    log: File,
    scope: Scope,
    start: Instant,
    delivered: u64,
    filtered: u64,
    written: u64,
}

pub fn log_path(first_file: &Path) -> PathBuf {
    first_file.with_extension("capture.jsonl")
}

impl Session {
    pub fn new(
        recorder: Recorder,
        scope: Scope,
        interface: &str,
        selection: &Selection,
        trace: &str,
    ) -> Result<Self, String> {
        let log = File::create_new(log_path(&recorder.paths[0]))
            .map_err(|e| format!("Cannot create capture summary: {e}"))?;
        let mut session = Self {
            recorder,
            log,
            scope,
            start: Instant::now(),
            delivered: 0,
            filtered: 0,
            written: 0,
        };
        let files: Vec<_> = session
            .recorder
            .paths
            .iter()
            .filter_map(|p| p.file_name()?.to_str())
            .collect();
        let event = json!({"event":"start","version":1,"scope":scope.label(),"interface":interface,
            "files":files,"epoch_ns":session.recorder.origin.epoch_ns,
            "offset_us":session.recorder.origin.offset_us});
        session.log(event)?;
        session.selection(selection, trace)?;
        Ok(session)
    }

    fn log(&mut self, mut event: Value) -> Result<(), String> {
        event["elapsed_us"] = json!(self.start.elapsed().as_micros());
        event["delivered"] = json!(self.delivered);
        event["written"] = json!(self.written);
        event["filtered"] = json!(self.filtered);
        writeln!(self.log, "{event}")
            .and_then(|_| self.log.flush())
            .map_err(|e| format!("Capture summary write failed: {e}"))
    }

    pub fn selection(&mut self, selection: &Selection, trace: &str) -> Result<(), String> {
        if self.scope == Scope::All {
            return Ok(());
        }
        let messages = selection.messages.as_ref().map(|names| {
            let mut names: Vec<_> = names.iter().collect();
            names.sort_unstable();
            names
        });
        self.log(json!({"event":"selection","messages":messages,
            "non_decoded":selection.non_decoded, "trace":trace}))
    }

    pub fn receive(
        &mut self,
        frame: &CanFrame,
        interface: &str,
        dbc_match: bool,
        trace: &TraceFilter,
    ) -> Result<(), String> {
        self.delivered += 1;
        let selected = match self.scope {
            Scope::All => self.recorder.record(frame, interface, None)?,
            Scope::FollowFilters => {
                dbc_match && self.recorder.record(frame, interface, Some(trace))?
            }
        };
        if selected {
            self.written += 1;
        } else {
            self.filtered += 1;
        }
        Ok(())
    }

    pub fn flush_if_due(&mut self) -> Result<(), String> {
        self.recorder.flush_if_due()
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.recorder.finish()?;
        self.log(json!({"event":"finish"}))
    }
}
