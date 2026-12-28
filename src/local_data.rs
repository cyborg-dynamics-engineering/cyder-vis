//! Per-user settings shared by the CAN controls and desktop updater.
use std::{
    env,
    path::{Path, PathBuf},
};

/// The package owns this path. Keep its launcher distinct from the hidden
/// Wayland entry that a portable copy may have installed in the user profile.
#[cfg(target_os = "linux")]
pub(crate) fn deb_installed() -> bool {
    static INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *INSTALLED
        .get_or_init(|| std::env::current_exe().is_ok_and(|p| p == Path::new("/usr/bin/cydervis")))
}

pub fn data_root() -> Result<PathBuf, String> {
    let root = if cfg!(windows) {
        env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env::home_dir().map(|home| home.join("Library/Application Support"))
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".local/share")))
    };
    root.filter(|path| path.is_absolute())
        .ok_or_else(|| "Cannot determine the user data directory.".into())
}

pub fn directory() -> Result<PathBuf, String> {
    Ok(
        data_root()?.join(if cfg!(any(windows, target_os = "macos")) {
            "CyderVis"
        } else {
            "cydervis"
        }),
    )
}
