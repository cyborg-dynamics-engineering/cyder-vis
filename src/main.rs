#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use cydervis::Document;
use std::{ffi::OsStr, path::Path};

const HELP: &str = "CyderVis — CAN dashboards, diagnostics and recording

Usage: cydervis [PROJECT.cydervis | FILE.cyderworkspace | --demo]
       cydervis web [--port PORT] [--demo] [--open]
       cydervis record --help
       cydervis compare --help

Open a project offline or use --demo to open the vehicle demonstration.
Use web to serve the desktop interface in a browser on this computer.
With no arguments, open the disconnected desktop workspace.
  -h, --help       Show this help
  -V, --version    Show the application version";

fn main() -> eframe::Result {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let help = |s: &OsStr| s == "--help" || s == "-h";
    match args.as_slice() {
        [] => return cydervis::run(),
        [arg] if help(arg) => {
            println!("{HELP}");
            #[cfg(any(windows, target_os = "macos"))]
            println!("\nRun the bundled CAN server with cydervis canserver --help");
        }
        [arg] if arg == "--version" || arg == "-V" => {
            println!("CyderVis {}", env!("CARGO_PKG_VERSION"))
        }
        [arg]
            if Path::new(arg)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("cyderworkspace")) =>
        {
            return cydervis::open(Document::Workspace(arg.into()));
        }
        [arg] if arg == "--demo" => return cydervis::open(Document::Example),
        [arg]
            if Path::new(arg)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("cydervis")) =>
        {
            return cydervis::open(Document::Project(arg.into()));
        }
        #[cfg(any(windows, target_os = "macos"))]
        [op, rest @ ..] if op == "canserver" => {
            if let Err(e) = cydervis::run_canserver(rest) {
                eprintln!("Cannot run canserver: {e}");
                std::process::exit(1);
            }
        }
        [op, arg] if op == "record" && help(arg) => println!("{}", cydervis::RECORD_USAGE),
        [op, arg] if op == "compare" && help(arg) => println!("{}", cydervis::COMPARE_USAGE),
        [op, arg] if op == "web" && help(arg) => println!("{}", cydervis::WEB_USAGE),
        [op, rest @ ..] if op == "web" => {
            if let Err(e) = cydervis::serve(rest) {
                eprintln!("Web server stopped · {e}");
                std::process::exit(1);
            }
        }
        [op, rest @ ..] if op == "record" => {
            if let Err(e) = cydervis::record(rest.to_vec()) {
                eprintln!("Recorder stopped · {e}");
                std::process::exit(1);
            }
        }
        [op, rest @ ..] if op == "compare" => {
            std::process::exit(cydervis::compare(rest.to_vec()).unwrap_or_else(|e| {
                eprintln!("{e}");
                3
            }));
        }
        _ => {
            eprintln!("{HELP}");
            std::process::exit(2);
        }
    }
    Ok(())
}
