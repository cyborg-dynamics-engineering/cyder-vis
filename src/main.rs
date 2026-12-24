#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    if command.as_deref() == Some(std::ffi::OsStr::new("record")) {
        std::process::exit(cydervis::record(args.collect()).map_or_else(
            |e| {
                eprintln!("Recorder stopped · {e}");
                1
            },
            |()| 0,
        ));
    }
    if command.as_deref() == Some(std::ffi::OsStr::new("compare")) {
        std::process::exit(cydervis::compare(args.collect()).unwrap_or_else(|e| {
            eprintln!("{e}");
            3
        }));
    }
    cydervis::run()
}
