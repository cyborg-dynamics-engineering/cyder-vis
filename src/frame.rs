//! Preserve received bytes that the classic cross-can type cannot represent.
use crosscan::can::CanFrame as Classic;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanFrame {
    pub trace_number: Option<u64>,
    pub meta: crate::provenance::Metadata,
    pub fd_flags: Option<u8>,
    classic: Classic,
    payload: Option<Box<[u8]>>,
}

impl From<Classic> for CanFrame {
    fn from(classic: Classic) -> Self {
        Self {
            trace_number: None,
            fd_flags: None,
            meta: Default::default(),
            classic,
            payload: None,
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
            fd_flags: None,
            meta: Default::default(),
            classic: Classic::new_error(id)?,
            payload: Some(bytes.into()),
        })
    }
    pub const LENGTHS: [usize; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64];
    pub fn fd(id: u32, extended: bool, flags: u8, data: &[u8]) -> Result<Self, &'static str> {
        if flags > 7 || !Self::LENGTHS.contains(&data.len()) {
            return Err("Invalid CAN FD flags or payload length");
        }
        let mut frame = if extended {
            Self::new_eff(id, &[])
        } else {
            Self::new(id, &[])
        }?;
        frame.fd_flags = Some(flags);
        frame.payload = Some(data.into());
        Ok(frame)
    }
    pub fn data(&self) -> &[u8] {
        self.payload
            .as_deref()
            .unwrap_or_else(|| self.classic.data())
    }
    pub fn dlc(&self) -> usize {
        if self.fd_flags.is_some() {
            return Self::LENGTHS
                .iter()
                .position(|&len| len == self.data().len())
                .unwrap();
        }
        self.payload
            .as_ref()
            .map_or(self.classic.dlc(), |bytes| bytes.len())
    }
    pub fn set_timestamp(&mut self, value: Option<u64>) {
        self.classic.set_timestamp(value);
    }
}
