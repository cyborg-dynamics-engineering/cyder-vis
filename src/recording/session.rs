//! Per-capture input accounting. Policy changes and frames are serialized by
//! the same capture lock, so a filter boundary is exact even for reordered stamps.
use super::Recorder;
use crate::frame::CanFrame;
use crate::health::Health;
use crate::{dbc_filter::Selection, trace_filter::TraceFilter};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
    revision: u32,
    recorder: Recorder,
    log: File,
    scope: Scope,
    start: Instant,
    delivered: u64,
    filtered: u64,
    written: u64,
    baseline: Health,
    latest: Health,
    finalized: bool,
}

pub fn log_path(first_file: &Path) -> PathBuf {
    first_file.with_extension("capture.jsonl")
}

impl Session {
    #[cfg(test)]
    pub fn full_disk(&mut self) {
        self.recorder.simulate_full_disk();
    }
    pub fn new(
        recorder: Recorder,
        scope: Scope,
        interface: &str,
        selection: &Selection,
        trace: &str,
        baseline: Health,
    ) -> Result<Self, String> {
        let log = File::create_new(log_path(&recorder.paths[0]))
            .map_err(|e| format!("Cannot create capture summary: {e}"))?;
        let mut session = Self {
            revision: 0,
            recorder,
            log,
            scope,
            start: Instant::now(),
            delivered: 0,
            filtered: 0,
            written: 0,
            baseline,
            latest: baseline,
            finalized: false,
        };
        let files: Vec<_> = session
            .recorder
            .paths
            .iter()
            .filter_map(|p| p.file_name()?.to_str())
            .collect();
        let event = json!({"event":"start","version":1,"scope":scope.label(),"interface":interface,
            "files":files,"map":0,"database":session.recorder.parser.digest,"epoch_ns":session.recorder.origin.epoch_ns,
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
        event["health"] = json!(self.latest.latest);
        event["service_loss"] = json!(self.latest.service_lost - self.baseline.service_lost);
        event["local_loss"] = json!(self.latest.local_lost - self.baseline.local_lost);
        event["error_frames"] = json!(self.latest.errors - self.baseline.errors);
        event["incomplete"] = json!(
            self.latest.lost() > self.baseline.lost()
                || matches!(
                    event["event"].as_str(),
                    Some("write_failure" | "premature_end")
                )
        );
        writeln!(self.log, "{event}")
            .and_then(|_| self.log.flush())
            .map_err(|e| format!("Capture summary write failed: {e}"))
    }

    pub fn database(&mut self, parser: &crate::can_parser::CanParser) -> Result<(), String> {
        self.log(json!({"event":"database","map":self.revision+1,"database":parser.digest,"previous":self.recorder.parser.digest}))?;
        self.revision += 1;
        if let Some(file) = &mut self.recorder.mf4 {
            file.version_boundary();
        }
        self.recorder.parser = parser.clone();
        Ok(())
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

    pub fn health(&mut self, health: Health) -> Result<Option<String>, String> {
        let loss = health.lost() > self.latest.lost();
        self.latest = health;
        self.log(json!({"event":if loss {"loss"} else {"health"}}))?;
        Ok(loss.then(|| {
            format!(
                "Incomplete recording · {} service drops · {} local drops",
                health.service_lost - self.baseline.service_lost,
                health.local_lost - self.baseline.local_lost
            )
        }))
    }

    pub fn interrupt(mut self, kind: &str, cause: String) -> String {
        let mut reason = cause;
        if let Err(e) = self.recorder.finish() {
            reason.push_str(&format!(" (finalization failed: {e})"));
        }
        if let Err(e) = self.log(json!({"event":kind,"reason":reason})) {
            reason.push_str(&format!(" ({e})"));
        }
        self.finalized = true;
        let label = if kind == "write_failure" {
            "write failure"
        } else {
            "premature end"
        };
        format!("Incomplete recording · {label} · {reason}")
    }

    pub fn finish(mut self, health: Health) -> Result<(), String> {
        self.latest = health;
        if let Err(e) = self.recorder.finish() {
            return Err(self.interrupt("write_failure", e));
        }
        self.finalized = true;
        self.log(json!({"event":"finish"}))
            .map_err(|e| format!("Incomplete recording summary · {e}"))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if !self.finalized {
            let _ = self.log(
                json!({"event":"premature_end","reason":"Recorder dropped without finalization"}),
            );
        }
    }
}
