mod common;
use std::process::Command;

#[test]
fn command_help_and_version_work_without_opening_a_window() {
    for (args, expected) in [
        (vec!["--help"], "--demo"),
        (vec!["--version"], env!("CARGO_PKG_VERSION")),
        (vec!["web", "--help"], "--port"),
        (vec!["compare", "--help"], "--align"),
        (vec!["record", "--help"], "--simulate"),
    ] {
        let result = Command::new(common::executable())
            .args(&args)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .output()
            .unwrap();
        assert!(result.status.success(), "{args:?}");
        assert!(String::from_utf8_lossy(&result.stdout).contains(expected));
    }
}
