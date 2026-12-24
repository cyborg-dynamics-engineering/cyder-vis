//! Typed DBC decoding shared by the live view, capture, and offline reader.
use can_dbc::{ByteOrder, Dbc, DbcError, Message, Signal};
use crosscan::can::CanFrame;
use std::{collections::HashMap, path::Path, sync::Arc};

pub fn read_dbc(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    Ok(match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => encoding_rs::WINDOWS_1252
            .decode_without_bom_handling(bytes)
            .0
            .into_owned(),
    })
}

#[derive(Debug)]
pub enum Error {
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
            Self::Io(e) => write!(f, "{e}"),
            Self::CanDbc(e) => write!(f, "Invalid DBC file: {e}"),
        }
    }
}

#[derive(Clone, Default)]
pub struct CanParser {
    dbc: Option<Arc<Dbc>>,
    index: Arc<HashMap<u32, usize>>,
}

impl CanParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn dbc(&self) -> Option<&Dbc> {
        self.dbc.as_deref()
    }

    pub fn open_dbc(&mut self, file_path: String) -> Result<(), Error> {
        let text = read_dbc(Path::new(&file_path))?;
        let dbc = Dbc::try_from(text.as_str()).map_err(Error::CanDbc)?;
        let mut index = HashMap::new();
        for (i, m) in dbc.messages.iter().enumerate() {
            index.entry(m.id.raw()).or_insert(i);
        }
        self.index = Arc::new(index);
        self.dbc = Some(Arc::new(dbc));
        Ok(())
    }

    pub fn message(&self, frame: &CanFrame) -> Option<&Message> {
        if frame.is_rtr() || frame.is_error() {
            return None;
        }
        let raw = frame.id() | if frame.is_extended() { 1 << 31 } else { 0 };
        self.dbc()?.messages.get(*self.index.get(&raw)?)
    }

    pub fn value(&self, message: &Message, signal: &Signal, data: &[u8]) -> Option<f64> {
        use can_dbc::{SignalExtendedValueType as Type, ValueType};
        let kind = self
            .dbc()?
            .extended_value_type_for_signal(message.id, &signal.name)
            .unwrap_or(&Type::SignedOrUnsignedInteger);
        let bits = raw_bits(data, signal.start_bit, signal.size, signal.byte_order)?;
        let raw = match kind {
            Type::IEEEfloat32Bit if signal.size == 32 => f32::from_bits(bits as u32) as f64,
            Type::IEEEdouble64bit if signal.size == 64 => f64::from_bits(bits),
            Type::SignedOrUnsignedInteger if signal.value_type == ValueType::Signed => {
                let shift = 64 - signal.size;
                ((bits << shift) as i64 >> shift) as f64
            }
            Type::SignedOrUnsignedInteger => bits as f64,
            _ => return None,
        };
        let value = raw * signal.factor + signal.offset;
        value.is_finite().then_some(value)
    }

    pub fn formatted(&self, message: &Message, signal: &Signal, data: &[u8]) -> String {
        let Some(value) = self.value(message, signal, data) else {
            return "N/A".into();
        };
        let mut text = format!("{value:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
        if signal.min < signal.max && (value < signal.min || value > signal.max) {
            text.push('*');
        }
        text
    }

    pub fn decode_for_recording(
        &self,
        frame: &CanFrame,
    ) -> Option<(String, Vec<crate::recording::DecodedSignal>)> {
        let message = self.message(frame)?;
        let mut signals = Vec::with_capacity(message.signals.len());
        for signal in &message.signals {
            let value = self.value(message, signal, frame.data())?;
            signals.push(crate::recording::DecodedSignal {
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
fn raw_bits(data: &[u8], start: u64, width: u64, order: ByteOrder) -> Option<u64> {
    if data.len() > 8 || start >= 64 || !(1..=64).contains(&width) {
        return None;
    }
    let mut bytes = [0u8; 8];
    bytes[..data.len()].copy_from_slice(data);
    let shift = match order {
        ByteOrder::LittleEndian => start,
        ByteOrder::BigEndian => start ^ 7,
    };
    if shift + width > data.len() as u64 * 8 {
        return None;
    }
    let value = match order {
        ByteOrder::LittleEndian => u64::from_le_bytes(bytes) >> shift,
        ByteOrder::BigEndian => u64::from_be_bytes(bytes) >> (64 - shift - width),
    };
    Some(value & (u64::MAX >> (64 - width)))
}

#[cfg(test)]
mod tests {
    use super::*;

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
