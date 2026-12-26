//! Compact can-utils log input. Keep file positions only and validate on open.
use super::reader::{CaptureInfo, CaptureRow, GroupInfo};
#[cfg(test)]
mod tests;
use crate::{can_parser::CanParser, frame::CanFrame, provenance::Event};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) struct Index {
    pub epoch: i128,
    offsets: Vec<(u64, u32, u32)>,
}

pub(super) fn nanos(time: &str) -> Option<i128> {
    let (sign, time) = time.strip_prefix('-').map_or((1, time), |s| (-1, s));
    let (secs, fraction) = time.split_once('.').unwrap_or((time, ""));
    if secs.is_empty()
        || fraction.len() > 9
        || !secs
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mut n = i128::from(secs.parse::<u64>().ok()?) * 1_000_000_000;
    if !fraction.is_empty() {
        n += fraction.parse::<i128>().ok()? * 10i128.pow(9 - fraction.len() as u32);
    }
    Some(sign * n)
}

fn parse(line: &[u8]) -> Result<(&str, &str, CanFrame), &'static str> {
    let mut fields = std::str::from_utf8(line)
        .map_err(|_| "Invalid text")?
        .split_ascii_whitespace();
    let stamp = fields
        .next()
        .and_then(|s| s.strip_prefix('(')?.strip_suffix(')'))
        .filter(|s| nanos(s).is_some_and(|n| u64::try_from(n).is_ok()))
        .ok_or("Expected (seconds.fraction) with up to nine decimal places")?;
    let channel = fields
        .next()
        .filter(|s| s.len() <= 64 && s.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or("Missing or invalid interface")?;
    let (id, body) = fields
        .next()
        .and_then(|s| s.split_once('#'))
        .ok_or("Expected ID#payload")?;
    if !matches!(id.len(), 3 | 8) || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Expected three or eight hex ID digits");
    }
    let extended = id.len() == 8;
    let id = u32::from_str_radix(id, 16).map_err(|_| "Invalid identifier")?;
    let error = id & 0x20000000 != 0;
    let (body, raw_dlc) = if let Some((body, raw)) = body.split_once('_') {
        let raw = (raw.len() == 1)
            .then(|| u8::from_str_radix(raw, 16).ok())
            .flatten()
            .ok_or("Invalid raw DLC")?;
        (body, Some(raw))
    } else {
        (body, None)
    };
    let mut frame = if let Some(dlc) = body.strip_prefix(['R', 'r']) {
        if error || dlc.len() > 1 {
            return Err("Invalid remote request");
        }
        CanFrame::new_remote(
            id,
            if dlc.is_empty() {
                0
            } else {
                dlc.parse().map_err(|_| "Invalid remote DLC")?
            },
            extended,
        )?
    } else {
        let (flags, bytes) = if let Some(data) = body.strip_prefix('#') {
            let flags = data
                .get(..1)
                .and_then(|s| u8::from_str_radix(s, 16).ok())
                .ok_or("Missing CAN FD flags")?;
            (Some(flags), &data[1..])
        } else {
            (None, body)
        };
        if bytes.len() > 128
            || !bytes.len().is_multiple_of(2)
            || !bytes.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Truncated or invalid hex payload");
        }
        let data = (0..bytes.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&bytes[i..i + 2], 16).unwrap())
            .collect::<Vec<_>>();
        if let Some(flags) = flags {
            CanFrame::fd(id, extended, flags, &data)?
        } else if error {
            CanFrame::error(id ^ 0x20000000, &data)?
        } else if extended {
            CanFrame::new_eff(id, &data)?
        } else {
            CanFrame::new(id, &data)?
        }
    };
    if let Some(raw) = raw_dlc {
        frame = frame.with_raw_dlc(raw)?;
    }
    frame.meta.event = match fields.next() {
        Some("R" | "RX") => Event::Rx,
        Some("T" | "TX") => Event::Tx,
        None => Event::Unknown,
        _ => return Err("Unsupported direction"),
    };
    if fields.next().is_some() {
        return Err("Unexpected trailing fields");
    }
    Ok((stamp, channel, frame))
}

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
