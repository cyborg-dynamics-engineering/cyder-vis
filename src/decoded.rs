#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Integer {
    Unsigned(u64),
    Signed(i64),
}
impl std::fmt::Display for Integer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Signed(n) => n.fmt(f),
            Self::Unsigned(n) => n.fmt(f),
        }
    }
}

pub struct DecodedSignal {
    pub integer: Option<Integer>,
    pub name: String,
    pub value: f64,
    pub unit: String,
}
