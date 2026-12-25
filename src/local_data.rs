//! Per-user settings shared by the CAN controls and desktop updater.
use std::{
    env,
    path::{Path, PathBuf},
};

pub fn data_root() -> Result<PathBuf, String> {
    let root = if cfg!(windows) {
        env::var_os("APPDATA").map(PathBuf::from)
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
    Ok(data_root()?.join(if cfg!(windows) {
        "CyderVis"
    } else {
        "cydervis"
    }))
}
