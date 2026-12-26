//! Typed DBC decoding shared by the live view, capture, and offline reader.
use crate::frame::CanFrame;
use can_dbc::{ByteOrder, Dbc, DbcError, Message, MultiplexIndicator as Mux, Signal};
use std::{collections::HashMap, path::Path, sync::Arc};

pub(crate) fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(digest, "{byte:02x}").unwrap();
    }
    digest
}

pub(crate) fn dbc_digest(text: &str) -> String {
    sha256(text.replace("\r\n", "\n").as_bytes())
}

pub fn read_dbc(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(decode_dbc(&bytes))
}

pub(crate) fn decode_dbc(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => encoding_rs::WINDOWS_1252
            .decode_without_bom_handling(bytes)
            .0
            .into_owned(),
    }
}

#[derive(Debug)]
pub enum Error {
    Ambiguous(String),
    Io(std::io::Error),
    CanDbc(DbcError),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ambiguous(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::CanDbc(e) => write!(f, "Invalid DBC file: {e}"),
        }
    }
}

#[derive(Clone, Copy)]
enum Layout {
    Plain,
    Selector(usize),
    Unsupported,
}

impl Layout {
    fn inspect(dbc: &Dbc, message: &Message) -> Self {
        if dbc
            .extended_multiplex
            .iter()
            .any(|m| m.message_id == message.id)
        {
            return Self::Unsupported;
        }
        let mut selector = None;
        let mut branches = false;
        for (index, signal) in message.signals.iter().enumerate() {
            match signal.multiplexer_indicator {
                Mux::Plain => {}
                Mux::MultiplexedSignal(_) => branches = true,
                Mux::Multiplexor
                    if selector.is_none()
                        && signal.value_type == can_dbc::ValueType::Unsigned
                        && matches!(
                            dbc.extended_value_type_for_signal(message.id, &signal.name),
                            None | Some(can_dbc::SignalExtendedValueType::SignedOrUnsignedInteger)
                        ) =>
                {
                    selector = Some(index)
                }
                _ => return Self::Unsupported,
            }
        }
        match selector {
            Some(i) => Self::Selector(i),
            None if branches => Self::Unsupported,
            None => Self::Plain,
        }
    }
}

/// The wire selector is evaluated before applying any physical scaling.
/// Unrecognised values share one common-only layout, even for a wide selector.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, Default)]
pub enum Branch {
    #[default]
    Plain,
    Selected(u64),
    Unknown,
    Raw(&'static str),
}

impl Branch {
    pub fn warning(self) -> Option<&'static str> {
        match self {
            Self::Raw(reason) => Some(reason),
            Self::Unknown => {
                Some("Unknown selector. Only common signals and the selector are decoded.")
            }
            _ => None,
        }
    }
}

pub struct SignalSet<'a> {
    pub message: &'a Message,
    pub branch: Branch,
}

impl<'a> SignalSet<'a> {
    pub fn active(&self, signal: &Signal) -> bool {
        if matches!(self.branch, Branch::Raw(_)) {
            return false;
        }
        match signal.multiplexer_indicator {
            Mux::Plain | Mux::Multiplexor => true,
            Mux::MultiplexedSignal(n) => self.branch == Branch::Selected(n),
            Mux::MultiplexorAndMultiplexedSignal(_) => false,
        }
    }

    // Preserve the original index. Two branches can occupy the same payload
    // bits and appear in the same display column but are different plot series.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &'a Signal)> {
        self.message
            .signals
            .iter()
            .enumerate()
            .filter(|(_, s)| self.active(s))
    }
}

#[derive(Clone, Default)]
pub struct CanParser {
    routed: Option<Arc<[CanParser; 2]>>,
    pub digest: String,
    dbc: Option<Arc<Dbc>>,
    index: Arc<HashMap<u32, (usize, Layout)>>,
}

#[derive(Default)]
pub struct Decoding {
    pub branch: Branch,
    pub measurements: Option<(String, Vec<crate::recording::DecodedSignal>)>,
}

impl CanParser {
    pub fn paired(first: &Self, second: &Self) -> Self {
        let mut parser = if first.dbc.is_some() {
            first.clone()
        } else {
            second.clone()
        };
        parser.routed = Some(Arc::new([first.clone(), second.clone()]));
        parser
    }
    pub fn for_bus(&self, bus: Option<u64>) -> Option<&Self> {
        match &self.routed {
            None => Some(self),
            Some(pair) => match bus {
                Some(1) => Some(&pair[0]),
                Some(2) => Some(&pair[1]),
                _ => None,
            },
        }
    }
    pub fn new() -> Self {
        Self::default()
    }

    pub fn dbc(&self) -> Option<&Dbc> {
        self.dbc.as_deref()
    }

    pub fn open_dbc(&mut self, file_path: String) -> Result<(), Error> {
        let text = read_dbc(Path::new(&file_path))?;
        let dbc = Dbc::try_from(text.as_str()).map_err(Error::CanDbc)?;
        let digest = dbc_digest(&text);

        *self = Self::from_database(dbc, digest)?;
        Ok(())
    }

    pub fn from_database(dbc: Dbc, digest: String) -> Result<Self, Error> {
        let mut index = HashMap::new();
        for (i, m) in dbc.messages.iter().enumerate() {
            if let Some((previous, _)) = index.insert(m.id.raw(), (i, Layout::inspect(&dbc, m))) {
                return Err(Error::Ambiguous(format!(
                    "Duplicate {} in {} and {}. Resolve this ID in the source DBC.",
                    crate::databases::label(m.id.raw()),
                    dbc.messages[previous].name,
                    m.name
                )));
            }
        }
        Ok(Self {
            digest,
            index: Arc::new(index),
            routed: None,
            dbc: Some(Arc::new(dbc)),
        })
    }

    pub fn signals(&self, frame: &CanFrame) -> Option<SignalSet<'_>> {
        if frame.is_rtr() || frame.is_error() {
            return None;
        }
        let raw = frame.id() | if frame.is_extended() { 1 << 31 } else { 0 };
        let &(index, layout) = self.index.get(&raw)?;
        let message = self.dbc()?.messages.get(index)?;
        let branch = match layout {
            Layout::Plain => Branch::Plain,
            Layout::Unsupported => Branch::Raw("Unsupported multiplex layout. Showing raw data."),
            Layout::Selector(_) if (frame.data().len() as u64) < message.size => {
                Branch::Raw("Short multiplexed frame. Showing raw data.")
            }
            Layout::Selector(i) => {
                let s = &message.signals[i];
                match raw_bits(frame.data(), s.start_bit, s.size, s.byte_order) {
                    None => Branch::Raw("Invalid selector layout. Showing raw data."),
                    Some(n)
                        if message
                            .signals
                            .iter()
                            .any(|s| s.multiplexer_indicator == Mux::MultiplexedSignal(n)) =>
                    {
                        Branch::Selected(n)
                    }
                    Some(_) => Branch::Unknown,
                }
            }
        };
        Some(SignalSet { message, branch })
    }

    pub fn value(&self, message: &Message, signal: &Signal, data: &[u8]) -> Option<f64> {
        self.number(message, signal, data).map(|(value, _)| value)
    }

    fn number(
        &self,
        message: &Message,
        signal: &Signal,
        data: &[u8],
    ) -> Option<(f64, Option<crate::recording::Integer>)> {
        use crate::recording::Integer;
        use can_dbc::{SignalExtendedValueType as Type, ValueType};
        let kind = self
            .dbc()?
            .extended_value_type_for_signal(message.id, &signal.name)
            .unwrap_or(&Type::SignedOrUnsignedInteger);
        let bits = raw_bits(data, signal.start_bit, signal.size, signal.byte_order)?;
        let mut exact = None;
        let raw = match kind {
            Type::IEEEfloat32Bit if signal.size == 32 => f32::from_bits(bits as u32) as f64,
            Type::IEEEdouble64bit if signal.size == 64 => f64::from_bits(bits),
            Type::SignedOrUnsignedInteger if signal.value_type == ValueType::Signed => {
                let shift = 64 - signal.size;
                let signed = (bits << shift) as i64 >> shift;
                exact = Some(Integer::Signed(signed));
                signed as f64
            }
            Type::SignedOrUnsignedInteger => {
                exact = Some(Integer::Unsigned(bits));
                bits as f64
            }
            _ => return None,
        };
        let value = raw * signal.factor + signal.offset;
        if signal.factor != 1.0 || signal.offset != 0.0 {
            exact = None;
        }
        value.is_finite().then_some((value, exact))
    }

    pub fn formatted(&self, message: &Message, signal: &Signal, data: &[u8]) -> String {
        let Some((value, integer)) = self.number(message, signal, data) else {
            return "N/A".into();
        };
        let mut text = integer.map_or_else(
            || {
                format!("{value:.4}")
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_string()
            },
            |n| n.to_string(),
        );
        if signal.min < signal.max && (value < signal.min || value > signal.max) {
            text.push('*');
        }
        text
    }

    pub fn decode_for_recording(&self, frame: &CanFrame) -> Decoding {
        let Some(active) = self.signals(frame) else {
            return Decoding::default();
        };
        Decoding {
            branch: active.branch,
            measurements: self.measurements(&active, frame),
        }
    }

    fn measurements(
        &self,
        active: &SignalSet<'_>,
        frame: &CanFrame,
    ) -> Option<(String, Vec<crate::recording::DecodedSignal>)> {
        if matches!(active.branch, Branch::Raw(_)) {
            return None;
        }
        let message = active.message;
        let mut signals = Vec::with_capacity(message.signals.len());
        for (_, signal) in active.iter() {
            let (value, integer) = self.number(message, signal, frame.data())?;
            signals.push(crate::recording::DecodedSignal {
                integer,
                name: signal.name.clone(),
                value,
                unit: signal.unit.clone(),
            });
        }
        Some((message.name.clone(), signals))
    }
}

// DBC numbers bits from the LSB in each byte. Motorola layouts specify the
// MSB of the signal first. Mirroring that bit within its byte gives the start
// in big-endian stream order, including signals that cross byte boundaries.
pub(crate) fn raw_bits(data: &[u8], start: u64, width: u64, order: ByteOrder) -> Option<u64> {
    if data.len() > 64 || start >= 512 || !(1..=64).contains(&width) {
        return None;
    }
    let little = order == ByteOrder::LittleEndian;
    let first = if little { start } else { start ^ 7 };
    let end = first + width;
    if end > data.len() as u64 * 8 {
        return None;
    }
    // A 64-bit field may straddle nine bytes. Read just the covered bytes
    // and preserve the DBC bit numbering for either byte order.
    let bytes = &data[(first / 8) as usize..end.div_ceil(8) as usize];
    let value = if little {
        bytes
            .iter()
            .rev()
            .fold(0u128, |v, &b| (v << 8) | u128::from(b))
            >> (first % 8)
    } else {
        bytes.iter().fold(0u128, |v, &b| (v << 8) | u128::from(b)) >> ((8 - end % 8) % 8)
    };
    Some(value as u64 & (u64::MAX >> (64 - width)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplex_selector_uses_wire_bits_before_scaling() {
        let mut parser = CanParser::new();
        parser.open_dbc("tests/multiplex.dbc".into()).unwrap();
        let frame = CanFrame::new(0x124, &[1, 99, 0, 0, 0, 0, 0, 0]).unwrap();
        let decoded = parser.decode_for_recording(&frame);
        assert_eq!(decoded.branch, Branch::Selected(1));
        let (_, signals) = decoded.measurements.unwrap();
        let values: Vec<_> = signals.iter().map(|s| (s.name.as_str(), s.value)).collect();
        assert_eq!(values, [("Bank", 12.), ("Second", 99.)]);
    }

    #[test]
    fn decoder_agrees_with_the_signal_bit_walk_for_every_classic_layout() {
        let source = include_str!("../tests/transmit.dbc");
        let mut dbc = Dbc::try_from(source).unwrap();
        let sig = &mut dbc.messages[0].signals[0];
        let data = [0x92, 0xb7, 0x08, 0xd2, 0x4f, 0xa3, 0x54, 0xef];
        for order in [ByteOrder::LittleEndian, ByteOrder::BigEndian] {
            sig.byte_order = order;
            for start in 0..64 {
                for width in 1..=64 {
                    sig.size = width;
                    sig.start_bit = start;
                    let expected =
                        crate::dbc_transmit::bit_positions(sig, 8)
                            .ok()
                            .map(|positions| {
                                let mut result = 0u64;
                                for (i, pos) in positions.into_iter().enumerate() {
                                    let bit = (data[pos / 8] >> (pos % 8)) & 1;
                                    let target = if order == ByteOrder::LittleEndian {
                                        i
                                    } else {
                                        width as usize - 1 - i
                                    };
                                    result |= u64::from(bit) << target;
                                }
                                result
                            });
                    assert_eq!(raw_bits(&data, start, width, order), expected);
                }
            }
            assert_eq!(raw_bits(&data[..1], 4, 16, order), None);
            assert_eq!(raw_bits(&data, u64::MAX, 2, order), None);
        }
    }
}
