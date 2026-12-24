//! Preserve received bytes that the classic cross-can type cannot represent.
use crosscan::can::CanFrame as Classic;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanFrame {
    pub trace_number: Option<u64>,
    pub meta: crate::provenance::Metadata,
    classic: Classic,
    error_bytes: Option<Box<[u8]>>,
}

impl From<Classic> for CanFrame {
    fn from(classic: Classic) -> Self {
        Self {
            trace_number: None,
            meta: Default::default(),
            classic,
            error_bytes: None,
        }
    }
}

impl std::ops::Deref for CanFrame {
    type Target = Classic;
    fn deref(&self) -> &Classic {
        &self.classic
    }
}

impl CanFrame {
    pub fn new(id: u32, data: &[u8]) -> Result<Self, &'static str> {
        Classic::new(id, data).map(Self::from)
    }
    pub fn new_eff(id: u32, data: &[u8]) -> Result<Self, &'static str> {
        Classic::new_eff(id, data).map(Self::from)
    }
    pub fn new_remote(id: u32, dlc: usize, extended: bool) -> Result<Self, &'static str> {
        Classic::new_remote(id, dlc, extended).map(Self::from)
    }
    #[cfg(test)]
    pub fn new_error(id: u32) -> Result<Self, &'static str> {
        Self::error(id, &[])
    }
    pub fn error(id: u32, bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() > 8 {
            return Err("CAN error payload exceeds 8 bytes");
        }
        Ok(Self {
            trace_number: None,
            meta: Default::default(),
            classic: Classic::new_error(id)?,
            error_bytes: Some(bytes.into()),
        })
    }
    pub fn data(&self) -> &[u8] {
        self.error_bytes
            .as_deref()
            .unwrap_or_else(|| self.classic.data())
    }
    pub fn dlc(&self) -> usize {
        self.error_bytes
            .as_ref()
            .map_or(self.classic.dlc(), |bytes| bytes.len())
    }
    pub fn set_timestamp(&mut self, value: Option<u64>) {
        self.classic.set_timestamp(value);
    }
}
