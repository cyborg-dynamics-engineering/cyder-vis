//! Frame provenance. The byte values are persistent MDF channel values.
macro_rules! codes {
    ($name:ident, $($tag:ident = $value:literal => $label:literal),+ ) => {
        #[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum $name {
            #[default]
            Unknown = 0,
            $($tag = $value),+
        }
        impl $name {
            pub fn read(code: u64) -> Self {
                match code { $($value => Self::$tag,)+ _ => Self::Unknown }
            }
            pub fn text(self) -> &'static str {
                match self { $(Self::$tag => $label,)+ Self::Unknown => "unknown" }
            }
        }
    }
}
codes!(Event,
    Rx = 1 => "RX", Local = 2 => "local echo", Submitted = 3 => "submitted",
    Accepted = 4 => "accepted", Failed = 5 => "failed", Tx = 6 => "TX"
);
codes!(Source,
    Hardware = 1 => "hardware", Host = 2 => "host", Socket = 3 => "kernel",
    App = 4 => "app", Device = 5 => "device"
);
codes!(Change,
    Stable = 1 => "stable", Fallback = 2 => "fallback", Reset = 3 => "restart",
    Wrap = 4 => "wrap", Reordered = 5 => "backstep", Started = 6 => "start"
);

impl Event {
    pub fn direction(self) -> &'static str {
        match self {
            Self::Rx => "RX",
            Self::Unknown => "unknown",
            _ => "TX",
        }
    }
    pub fn attempt(self) -> bool {
        matches!(self, Self::Submitted | Self::Failed)
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub event: Event,
    pub source: Source,
    pub change: Change,
}

impl Metadata {
    pub fn label(self) -> String {
        let mut label = format!("{} · {}", self.event.text(), self.source.text());
        if !matches!(self.change, Change::Stable | Change::Unknown) {
            label.push_str(" · ");
            label.push_str(self.change.text());
        }
        label
    }
}
