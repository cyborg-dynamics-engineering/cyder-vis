use crate::frame::{CanFrame as Frame, Classic as CanFrame};
use std::time::Duration;
pub enum Command {
    Send(CanFrame),
    SendFd(Frame),
    Schedule {
        key: u64,
        frame: CanFrame,
        period: Duration,
    },
    Cancel(u64),
}
