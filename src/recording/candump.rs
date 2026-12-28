//! Compact can-utils log input. Keep file positions only and validate on open.
use super::reader::{CaptureInfo, CaptureRow, GroupInfo};
#[cfg(test)]
mod tests;
use crate::can_parser::CanParser;
#[cfg(test)]
use crate::frame::CanFrame;
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) struct Index {
    pub epoch: i128,
    offsets: Vec<(u64, u32, u32)>,
}

pub(super) use crate::candump_line::nanos;
use crate::candump_line::parse;

impl Index {
    pub fn read(
        file: &mut File,
        cancel: &AtomicBool,
        limit: usize,
    ) -> Result<(Self, CaptureInfo), String> {
        let mut input = BufReader::new(file);
        let mut line = Vec::new();
        let mut offsets = Vec::new();
        let mut at = 0;
        let mut epoch = 0;
        for number in 1..=u32::MAX {
            if cancel.load(Ordering::Relaxed) {
                return Err("Log loading cancelled.".into());
            }
            line.clear();
            let size = input
                .by_ref()
                .take(2049)
                .read_until(b'\n', &mut line)
                .map_err(|e| format!("Log line {number}: {e}"))?;
            if size == 0 {
                break;
            }
            if size > 2048 {
                return Err(format!("Log line {number} exceeds 2048 bytes."));
            }
            if !line.trim_ascii().is_empty() {
                if offsets.len() == limit {
                    return Err(format!("Log exceeds {limit} events."));
                }
                let (stamp, _, _) = parse(&line).map_err(|e| format!("Log line {number}: {e}"))?;
                if offsets.is_empty() {
                    epoch = nanos(stamp).unwrap();
                }
                offsets.push((at, size as u32, number));
            }
            at += size as u64;
        }
        if offsets.is_empty() {
            return Err("No candump events in this log.".into());
        }
        let info = CaptureInfo {
            version: "candump".into(),
            start_time_ns: epoch.to_string(),
            groups: vec![GroupInfo {
                name: "candump".into(),
                kind: "can",
                description: "CAN frames",
                records: offsets.len() as u64,
                columns: Vec::new(),
            }],
        };
        Ok((Self { epoch, offsets }, info))
    }

    pub fn row(
        &self,
        file: &mut File,
        index: u64,
        parser: &CanParser,
    ) -> Result<CaptureRow, String> {
        let &(at, len, n) = self
            .offsets
            .get(index as usize)
            .ok_or("Unknown log record.")?;
        let mut line = [0u8; 2048];
        let bytes = &mut line[..len as usize];
        file.seek(SeekFrom::Start(at))
            .and_then(|_| file.read_exact(bytes))
            .map_err(|e| format!("Log line {n}: {e}"))?;
        let (time, interface, frame) = parse(bytes).map_err(|e| format!("Log line {n}: {e}"))?;
        Ok(CaptureRow::can(
            time.into(),
            interface.into(),
            None,
            frame,
            parser,
        ))
    }
}
