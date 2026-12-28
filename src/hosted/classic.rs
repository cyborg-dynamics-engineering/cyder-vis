//! A decoded log entry needs no socket or runtime. The native crosscan
//! transport depends on multithreaded Tokio, which cannot run in a browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Classic {
    id: u32,
    extended: bool,
    data: Box<[u8]>,
    remote: Option<usize>,
    error: bool,
    timestamp: Option<u64>,
}

impl Classic {
    fn from_bytes(id: u32, extended: bool, data: &[u8]) -> Result<Self, &'static str> {
        if id > if extended { 0x1fff_ffff } else { 0x7ff } || data.len() > 8 {
            return Err("Invalid classical CAN identifier or payload length");
        }
        Ok(Self {
            id,
            extended,
            data: data.into(),
            remote: None,
            error: false,
            timestamp: None,
        })
    }

    pub fn new(id: u32, data: &[u8]) -> Result<Self, &'static str> {
        Self::from_bytes(id, false, data)
    }
    pub fn new_eff(id: u32, data: &[u8]) -> Result<Self, &'static str> {
        Self::from_bytes(id, true, data)
    }
    pub fn new_remote(id: u32, dlc: usize, extended: bool) -> Result<Self, &'static str> {
        if dlc > 8 {
            return Err("Remote DLC exceeds 8");
        }
        Ok(Self {
            remote: Some(dlc),
            ..Self::from_bytes(id, extended, &[])?
        })
    }
    pub fn new_error(id: u32) -> Result<Self, &'static str> {
        Ok(Self {
            error: true,
            extended: false,
            ..Self::new_eff(id, &[])?
        })
    }
    pub fn id(&self) -> u32 {
        self.id
    }
    pub fn is_extended(&self) -> bool {
        self.extended
    }
    pub fn is_error(&self) -> bool {
        self.error
    }
    pub fn is_rtr(&self) -> bool {
        self.remote.is_some()
    }
    pub fn dlc(&self) -> usize {
        self.remote.unwrap_or(self.data.len())
    }
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    pub fn timestamp(&self) -> Option<u64> {
        self.timestamp
    }
    pub fn set_timestamp(&mut self, t: Option<u64>) {
        self.timestamp = t;
    }
}
