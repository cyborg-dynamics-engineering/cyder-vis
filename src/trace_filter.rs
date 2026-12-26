//! candump-compatible filters for the trace and opt-in filtered recordings.
use crate::frame::CanFrame;

const EFF: u32 = 0x8000_0000;
const RTR: u32 = 0x4000_0000;
const ERR: u32 = 0x2000_0000;

#[derive(Clone, Debug, Default)]
pub struct TraceFilter {
    alternatives: Vec<TraceFilter>,
    interface: Option<String>,
    rules: Vec<Rule>,
    join: bool,
    errors: u32,
    fd: Option<bool>,
    flags: u8,
}

#[derive(Clone, Debug)]
struct Rule {
    id: u32,
    mask: u32,
    inverted: bool,
}

impl TraceFilter {
    pub fn parse(input: &str) -> Result<Self, String> {
        if input.len() > 64 * 1024 {
            return Err("Filter expression exceeds 64 KiB.".into());
        }
        let mut filter = Self::default();
        if input.contains('|') {
            for group in input.split('|') {
                if group.trim().is_empty() || filter.alternatives.len() >= 128 {
                    return Err("Use up to 128 non-empty filters separated by |.".into());
                }
                filter.alternatives.push(Self::parse(group)?);
            }
            return Ok(filter);
        }
        if input.trim().is_empty() {
            return Ok(filter);
        }
        // A bare three- or eight-digit ID is an exact standard or extended match.
        let id = input.trim();
        if matches!(id.len(), 3 | 8) && id.bytes().all(|b| b.is_ascii_hexdigit()) {
            let value = hex(id)?;
            let extended = id.len() == 8;
            if value > if extended { 0x1fff_ffff } else { 0x7ff } {
                return Err("CAN ID is outside the selected frame format.".into());
            }
            filter.rules.push(Rule {
                id: value | if extended { EFF } else { 0 },
                mask: EFF | 0x1fff_ffff,
                inverted: false,
            });
            return Ok(filter);
        }
        for (index, token) in input.trim().split(',').map(str::trim).enumerate() {
            if matches!(token, "@fd" | "@classic" | "@brs" | "@esi") {
                let fd = token != "@classic";
                if filter.fd.is_some_and(|previous| previous != fd) {
                    return Err("Choose classic CAN or FD.".into());
                }
                filter.fd = Some(fd);
                filter.flags |= match token {
                    "@brs" => 1,
                    "@esi" => 2,
                    _ => 0,
                };
            } else if token == "j" || token == "J" {
                filter.join = true;
            } else if let Some(mask) = token.strip_prefix('#') {
                filter.errors = hex(mask)? & 0x1fff_ffff;
            } else if let Some((id, mask)) = token.split_once(':').or_else(|| token.split_once('~'))
            {
                let id_value = hex(id)?;
                filter.rules.push(Rule {
                    id: id_value | if id.len() == 8 { EFF } else { 0 },
                    mask: hex(mask)? & !ERR,
                    inverted: token.contains('~') || id_value & ERR != 0,
                });
            } else if index == 0
                && !token.is_empty()
                && token.len() <= 15
                && token
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
            {
                filter.interface = Some(token.to_owned());
            } else {
                return Err(format!(
                    "Invalid filter '{token}'. Use ID:MASK, ID~MASK, #ERROR_MASK or j."
                ));
            }
        }
        Ok(filter)
    }

    pub fn matches(&self, frame: &CanFrame, interface: &str) -> bool {
        if !self.alternatives.is_empty() {
            return self
                .alternatives
                .iter()
                .any(|item| item.matches(frame, interface));
        }
        if self.fd.is_some_and(|fd| fd != frame.fd_flags.is_some())
            || frame.fd_flags.unwrap_or(0) & self.flags != self.flags
        {
            return false;
        }
        if let Some(expected) = &self.interface
            && expected != "any"
            && expected != interface
        {
            return false;
        }
        if frame.is_error() {
            return frame.id() & self.errors != 0;
        }
        let id = frame.id()
            | if frame.is_extended() { EFF } else { 0 }
            | if frame.is_rtr() { RTR } else { 0 };
        let matches = |rule: &Rule| ((id & rule.mask) == (rule.id & rule.mask)) != rule.inverted;
        self.rules.is_empty()
            || if self.join {
                self.rules.iter().all(matches)
            } else {
                self.rules.iter().any(matches)
            }
    }
}

fn hex(input: &str) -> Result<u32, String> {
    if input.is_empty() || input.len() > 8 || !input.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("Invalid hexadecimal ID or mask: '{input}'"));
    }
    u32::from_str_radix(input, 16).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(filter: &str, frame: CanFrame) -> bool {
        TraceFilter::parse(filter).unwrap().matches(&frame, "can0")
    }

    #[test]
    fn alternatives_keep_id_format_interface_and_flags_independent() {
        let expr = "123 | 00000124 | can0,@brs,300:700 | can1,500:700";
        assert!(matches(expr, CanFrame::new(0x123, &[]).unwrap()));
        assert!(!matches(expr, CanFrame::new_eff(0x123, &[]).unwrap()));
        assert!(!matches(expr, CanFrame::new(0x124, &[]).unwrap()));
        assert!(matches(expr, CanFrame::new_eff(0x124, &[]).unwrap()));
        assert!(matches(
            expr,
            CanFrame::fd(0x301, false, 1, &[0; 12]).unwrap()
        ));
        assert!(!matches(expr, CanFrame::new(0x301, &[]).unwrap()));
        assert!(!matches(expr, CanFrame::new(0x500, &[]).unwrap()));
        for invalid in ["123 | ", "| 123", "800", "20000000", "123 || 124"] {
            assert!(TraceFilter::parse(invalid).is_err());
        }
    }

    #[test]
    fn masks_or_inversion_and_join() {
        assert!(!matches("20000123:7FF", CanFrame::new(0x123, &[]).unwrap()));
        assert!(matches("", CanFrame::new(0x123, &[]).unwrap()));
        assert!(matches(
            "123:7FF,400:700",
            CanFrame::new(0x456, &[]).unwrap()
        ));
        assert!(!matches(
            "123:7FF,400:700",
            CanFrame::new(0x223, &[]).unwrap()
        ));
        assert!(!matches("400~700", CanFrame::new(0x456, &[]).unwrap()));
        assert!(matches(
            "j,400:700,450~7F0",
            CanFrame::new(0x460, &[]).unwrap()
        ));
        assert!(!matches(
            "400:700,450~7F0,J",
            CanFrame::new(0x456, &[]).unwrap()
        ));
        assert!(!matches("0~0", CanFrame::new(0x123, &[]).unwrap()));
    }

    #[test]
    fn extended_and_remote_flags() {
        assert!(matches("123:7FF", CanFrame::new_eff(0x123, &[]).unwrap()));
        assert!(matches(
            "123:7FF",
            CanFrame::new_remote(0x123, 0, false).unwrap()
        ));
        assert!(matches("123:C00007FF", CanFrame::new(0x123, &[]).unwrap()));
        assert!(!matches(
            "123:C00007FF",
            CanFrame::new_eff(0x123, &[]).unwrap()
        ));
        assert!(!matches(
            "123:C00007FF",
            CanFrame::new_remote(0x123, 0, false).unwrap()
        ));
        assert!(matches(
            "00000123:DFFFFFFF",
            CanFrame::new_eff(0x123, &[]).unwrap()
        ));
        assert!(!matches(
            "00000123:DFFFFFFF",
            CanFrame::new(0x123, &[]).unwrap()
        ));
    }

    #[test]
    fn errors_and_interface_prefix() {
        assert!(!matches("", CanFrame::new_error(4).unwrap()));
        assert!(matches(
            "any,0~0,#00000004",
            CanFrame::new_error(4).unwrap()
        ));
        assert!(!matches("0:0,#00000002", CanFrame::new_error(4).unwrap()));
        assert!(matches("can0,123:7FF", CanFrame::new(0x123, &[]).unwrap()));
        assert!(!matches("can1,123:7FF", CanFrame::new(0x123, &[]).unwrap()));
    }

    #[test]
    fn rejects_malformed_filters() {
        for input in [
            "123:",
            "123:xyz",
            "123:7ff,",
            ":7ff",
            "0:100000000",
            "0::0",
            "#",
            "j,bad",
        ] {
            assert!(TraceFilter::parse(input).is_err(), "{input}");
        }
    }
}
