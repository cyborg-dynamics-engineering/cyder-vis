use std::path::PathBuf;

pub fn executable() -> PathBuf {
    let binary = PathBuf::from(env!("CARGO_BIN_EXE_cydervis"));
    if binary.is_file() {
        return binary;
    }

    // A cross-built test suite can be moved to a different machine together
    // with the executable, so the original Cargo path may no longer exist.
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("cydervis{}", std::env::consts::EXE_SUFFIX))
}
