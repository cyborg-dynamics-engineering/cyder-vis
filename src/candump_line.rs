use crate::{frame::CanFrame, provenance::Event};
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

pub(crate) fn parse(line: &[u8]) -> Result<(&str, &str, CanFrame), &'static str> {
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
