use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum Tab {
    Interface,
    Receive,
    Timing,
    #[serde(alias = "Plot")]
    Dashboard,
    Transmit,
    Dbc,
    Trace,
}

pub(crate) const TABS: [Tab; 7] = [
    Tab::Interface,
    Tab::Dashboard,
    Tab::Receive,
    Tab::Timing,
    Tab::Transmit,
    Tab::Dbc,
    Tab::Trace,
];

impl Tab {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Interface => "Interface",
            Self::Receive => "Receive",
            Self::Timing => "Timing",
            Self::Dashboard => "Dashboard",
            Self::Transmit => "Transmit",
            Self::Dbc => "DBC",
            Self::Trace => "Trace",
        }
    }
}
