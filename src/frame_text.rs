use crate::{frame, timestamps};
/// Converts a CanFrame into a String representation
pub(crate) fn format_can_frame(frame: &frame::CanFrame, origin: timestamps::Origin) -> String {
    let mut frame_string = String::new();

    let us = frame.timestamp().unwrap_or_default();
    frame_string.push_str(&timestamps::format_seconds(origin.timestamp_us(us)));
    frame_string.push_str("  ");

    if frame.is_error() {
        frame_string.push_str(&format!("ERR {:08X}   ", frame.id()));
    } else if frame.is_extended() {
        frame_string.push_str(&format!("{:08X}   ", frame.id()));
    } else {
        frame_string.push_str(&format!("{:03X}   ", frame.id()));
    }

    frame_string.push_str(&format!("[{:?}]  ", frame.dlc()));
    if let Some(label) = frame.fd_label() {
        frame_string.push_str(&label);
        frame_string.push(' ');
    }
    if frame.is_rtr() {
        frame_string.push_str("RTR");
    }

    for byte in frame.data() {
        frame_string.push_str(&format!("{:02X} ", byte));
    }

    frame_string
}
