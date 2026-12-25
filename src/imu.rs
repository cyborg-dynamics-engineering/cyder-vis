//! Optional device-02 inspection profile. Only two zero-data extended
//! requests are representable. Never infer a response from a local echo.
use crate::{can_parser::CanParser, frame::CanFrame, provenance::Event};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const DBC: &str = "afaa460222518f14a11ff373ef973b781d0a985546c9e5c99663462f73472036";
const INFO: u32 = 0x002;
const STATUS: u32 = 0x90002;
const ACK: u32 = 0x91002;
const NACK: u32 = 0x90302;
const CONFIG: [u32; 10] = [
    0x40102, 0x40202, 0x40302, 0x40402, 0x40502, 0x40602, 0x41102, 0x41202, 0x41302, 0x41402,
];
const TIMEOUT: u64 = 1_000_000;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub baseline: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    Product,
    Config,
}
impl Read {
    pub fn id(self) -> u32 {
        match self {
            Self::Product => 0xfff02,
            Self::Config => 0x40802,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Product => "GetProductInfo",
            Self::Config => "GetConfig",
        }
    }
    fn replies(self) -> &'static [u32] {
        match self {
            Self::Product => &[INFO],
            Self::Config => &CONFIG,
        }
    }
}

struct Pending {
    request: Read,
    deadline: u64,
    accepted: bool,
    missing: BTreeSet<u32>,
}

#[derive(Default, Clone)]
pub struct View {
    pub values: BTreeMap<String, String>,
    pub result: String,
    pub ack: bool,
    pub busy: bool,
    pub uncertain: bool,
}

#[derive(Default)]
pub struct Inspector {
    pub view: View,
    pending: Option<Pending>,
}
impl Inspector {
    pub fn compatible(parser: &CanParser) -> bool {
        parser.digest == DBC
    }

    pub fn start(&mut self, read: Read, now: u64) -> Result<crosscan::can::CanFrame, String> {
        if self.pending.is_some() {
            return Err("Wait for the outstanding read.".into());
        }
        if self.view.uncertain {
            return Err("Reconnect before retrying. Replies carry no transaction number.".into());
        }
        let frame = crosscan::can::CanFrame::new_eff(read.id(), &[])?;
        self.view.ack = false;
        self.view.busy = true;
        self.view.result = format!("Queued {} · 0x{:08X}", read.name(), read.id());
        self.pending = Some(Pending {
            request: read,
            deadline: now.saturating_add(TIMEOUT),
            accepted: false,
            missing: read.replies().iter().copied().collect(),
        });
        Ok(frame)
    }
    fn finish(&mut self, result: String, uncertain: bool) {
        if let Some(p) = self.pending.take() {
            self.view.result = format!("{} · {result}", p.request.name());
            self.view.busy = false;
            self.view.uncertain = uncertain;
        }
    }
    pub fn cancel(&mut self, reason: &str) {
        self.finish(reason.into(), true);
    }
    pub fn advance(&mut self, now: u64) {
        if let Some(p) = &self.pending
            && now >= p.deadline
        {
            let absent = p
                .missing
                .iter()
                .map(|id| format!("{id:08X}"))
                .collect::<Vec<_>>()
                .join(", ");
            self.finish(format!("Timeout · missing {absent}"), true);
        }
    }
    pub fn observe(&mut self, parser: &CanParser, frame: &CanFrame, now: u64) {
        self.advance(now);
        if !frame.is_extended() || frame.is_rtr() || frame.is_error() || frame.fd_flags.is_some() {
            return;
        }
        let id = frame.id();
        if frame.meta.event != Event::Rx {
            if let Some(p) = &mut self.pending
                && id == p.request.id()
                && frame.data().is_empty()
            {
                match frame.meta.event {
                    Event::Accepted => {
                        p.accepted = true;
                        p.deadline = now.saturating_add(TIMEOUT);
                        self.view.result = format!("{} · waiting for reply", p.request.name());
                    }
                    Event::Failed => self.cancel("Transport write failed"),
                    _ => {}
                }
            }
            return;
        }
        let relevant = id == INFO || CONFIG.contains(&id);
        if !relevant && !matches!(id, STATUS | ACK | NACK) {
            return;
        }
        let valid = parser
            .signals(frame)
            .is_some_and(|s| s.message.size == frame.data().len() as u64);
        let data = valid
            .then(|| parser.decode_for_recording(frame).measurements)
            .flatten();
        if let Some((name, signals)) = &data
            && (relevant || id == STATUS)
        {
            for s in signals {
                self.view
                    .values
                    .insert(format!("{name}.{}", s.name), s.value.to_string());
            }
        }
        let Some(p) = &mut self.pending else { return };
        if !p.accepted || id == STATUS {
            return;
        }
        if data.is_none() {
            self.finish(
                format!("Mismatched response · invalid 0x{id:08X} payload"),
                true,
            );
        } else if id == NACK {
            self.finish(
                format!("Device NACK · status 0x{:02X} (untagged)", frame.data()[0]),
                true,
            );
        } else if id == ACK {
            let command = u32::from_le_bytes(frame.data().try_into().unwrap());
            if command != p.request.id() {
                self.finish(format!("Mismatched ACK for 0x{command:08X}"), true);
            } else {
                self.view.ack = true;
            }
        } else if !p.request.replies().contains(&id) || id == 0x40102 && frame.data() != [2] {
            self.finish(format!("Mismatched response · 0x{id:08X}"), true);
        } else {
            p.missing.remove(&id);
            if p.missing.is_empty() {
                self.finish("Success · all expected data received".into(), false);
            } else {
                self.view.result = format!(
                    "{} · {} replies outstanding",
                    p.request.name(),
                    p.missing.len()
                );
            }
        }
    }
}
#[cfg(test)]
mod tests;
