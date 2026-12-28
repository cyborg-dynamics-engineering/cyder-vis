mod adapter_discovery;
mod canserver;
#[cfg(any(windows, target_os = "macos"))]
pub use canserver::run as run_canserver;
mod can_io;
mod can_parser;
mod candump_line;
mod databases;
mod dbc_filter;
mod dbc_tool;
mod dbc_transmit;
mod deadline_timer;
mod decoded;
mod fd;
mod frame;
mod frequency;
mod health;
mod history;
mod incident;
mod interface_manager;
mod interface_registry;
mod lanes;
#[cfg(target_os = "macos")]
mod mac_can;
mod motion;
mod recording;
mod sample;
#[cfg(windows)]
mod service_can;
#[cfg(target_os = "linux")]
mod socket_can;
mod style;
mod system_tools;
mod tabs;
mod timestamps;
mod timing;
mod trace_filter;

mod app;
mod engine;
mod interfaces;
mod live;
mod local_data;
mod popup;
mod probe;
mod provenance;
mod transmit;
mod updates;
mod web;

pub use app::{Document, open, run};
use crosscan::can::CanFrame;
pub use engine::headless::{RECORD_USAGE, record};
pub use recording::compare::{COMPARE_USAGE, cli as compare};
pub use web::{WEB_USAGE, serve};

/// Returns the estimated size in bits of a given CanFrame when it is on the CAN bus
fn can_frame_bits(frame: &CanFrame) -> usize {
    let base = if frame.is_extended() { 67 } else { 47 }; // All non-data fields
    let data_bits = frame.dlc() * 8;
    let est_stuff = ((base + data_bits) as f32 * 0.2) as usize; // Estimate 20% bit stuffing on average

    base + data_bits + est_stuff
}

/// Converts a CanFrame into a String representation
fn format_can_frame(frame: &frame::CanFrame, origin: timestamps::Origin) -> String {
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
