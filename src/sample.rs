use crate::frame::CanFrame;
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, serde::Serialize, serde::Deserialize,
)]
pub struct Id(pub u32, pub bool);

impl Id {
    pub fn of(f: &CanFrame) -> Self {
        Self(f.id(), f.is_extended())
    }
    pub fn text(self, hex: bool) -> String {
        match (hex, self.1) {
            (true, true) => format!("0x{:08X}", self.0),
            (true, false) => format!("0x{:03X}", self.0),
            (false, true) => format!("0d{:09}", self.0),
            (false, false) => format!("0d{:04}", self.0),
        }
    }
}

pub struct Sample {
    pub frame: CanFrame,
    pub hz: f32,
}
