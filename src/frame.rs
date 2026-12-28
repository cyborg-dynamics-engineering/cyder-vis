//! Preserve received bytes that the classic cross-can type cannot represent.
#[cfg(target_arch = "wasm32")]
pub(crate) use crate::classic::Classic;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use crosscan::can::CanFrame as Classic;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanFrame {
    pub trace_number: Option<u64>,
    pub meta: crate::provenance::Metadata,
    pub fd_flags: Option<u8>,
    pub rates: Option<crate::fd::Rates>,
    classic: Classic,
    payload: Option<Box<[u8]>>,
    raw_dlc: Option<u8>,
}

impl From<Classic> for CanFrame {
    fn from(classic: Classic) -> Self {
        Self {
            trace_number: None,
            fd_flags: None,
            rates: None,
            meta: Default::default(),
            classic,
            payload: None,
            raw_dlc: None,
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
            rates: None,
            meta: Default::default(),
            classic: Classic::new_error(id)?,
            payload: Some(bytes.into()),
            raw_dlc: None,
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
    pub fn fd_label(&self) -> Option<String> {
        let flags = self.fd_flags?;
        Some(format!(
            "FD{}{} · DLC {} · {} B",
            if flags & 1 != 0 { " BRS" } else { "" },
            if flags & 2 != 0 { " ESI" } else { "" },
            self.dlc(),
            self.data().len()
        ))
    }
    /// Approximate occupied time in equivalent nominal-rate bits. With
    /// BRS only the ESI, DLC, payload and CRC use the faster clock.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn nominal_bits(&self) -> usize {
        let Some(flags) = self.fd_flags else {
            return crate::can_frame_bits(self);
        };
        let n = self.data().len();
        let arbitration = if self.is_extended() { 36 } else { 17 };
        let fast = 5 + 8 * n;
        let crc = if n <= 16 { 27 } else { 32 };
        let data = fast + fast / 5 + crc;
        let nominal = arbitration + arbitration / 5 + 13;
        if flags & 1 != 0
            && let Some(r) = self.rates.filter(|r| r.known())
        {
            nominal + (data as u64 * u64::from(r.nominal)).div_ceil(u64::from(r.data)) as usize
        } else {
            nominal + data
        }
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
        if let Some(raw) = self.raw_dlc {
            return usize::from(raw);
        }
        self.payload
            .as_ref()
            .map_or(self.classic.dlc(), |bytes| bytes.len())
    }
    pub fn with_raw_dlc(mut self, raw: u8) -> Result<Self, &'static str> {
        if self.fd_flags.is_some()
            || self.is_error()
            || self.classic.dlc() != 8
            || !(9..=15).contains(&raw)
        {
            return Err("Raw DLC must be 9–15 on a Classical CAN frame with length 8");
        }
        self.raw_dlc = Some(raw);
        Ok(self)
    }
    pub fn set_timestamp(&mut self, value: Option<u64>) {
        self.classic.set_timestamp(value);
    }
}
