use std::ffi::OsStr;
use std::path::PathBuf;

pub fn find_in_path(name: &str, search_path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(search_path).find_map(|directory| {
        if directory.as_os_str().is_empty() {
            return None;
        }
        let path = directory.join(name);
        let metadata = path.metadata().ok()?;
        if !metadata.is_file() {
            return None;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o111 == 0 {
                return None;
            }
        }
        Some(path)
    })
}

pub fn can_utils_warning() -> String {
    if !cfg!(target_os = "linux") {
        return String::new();
    }
    can_utils_warning_on_path(&std::env::var_os("PATH").unwrap_or_default())
}

fn can_utils_warning_on_path(path: &OsStr) -> String {
    let missing = missing_tools(&["candump", "cansend"], path);
    if missing.is_empty() {
        String::new()
    } else {
        format!(
            "Missing Linux can-utils tools: {}. Install can-utils (Debian/Ubuntu: sudo apt install can-utils) and ensure its tools are on PATH.",
            missing.join(", ")
        )
    }
}

fn missing_tools<'a>(tools: &[&'a str], path: &OsStr) -> Vec<&'a str> {
    tools
        .iter()
        .copied()
        .filter(|name| find_in_path(name, path).is_none())
        .collect()
}

pub enum InstallPrompt {
    LinuxApt,
    LinuxOther,
    Mac,
}

impl InstallPrompt {
    pub fn detect() -> Option<Self> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        if cfg!(target_os = "linux") && !can_utils_warning_on_path(&path).is_empty() {
            return Some(if find_in_path("apt", &path).is_some() {
                Self::LinuxApt
            } else {
                Self::LinuxOther
            });
        }
        if cfg!(target_os = "macos") {
            // Finder launches may omit Cargo's bin directory from PATH.
            let cargo_home = std::env::var_os("CARGO_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::home_dir().map(|home| home.join(".cargo")));
            let cargo_bin = cargo_home.map(|home| home.join("bin")).unwrap_or_default();
            let missing = missing_tools(&["canserver", "candump", "cansend"], &path);
            if missing
                .iter()
                .any(|name| find_in_path(name, cargo_bin.as_os_str()).is_none())
            {
                return Some(Self::Mac);
            }
        }
        None
    }

    pub fn open(&self, ctx: &egui::Context) -> Result<(), String> {
        match self {
            Self::LinuxApt => open_apt_terminal(&std::env::var_os("PATH").unwrap_or_default()),
            Self::LinuxOther => Ok(()),
            Self::Mac => {
                ctx.open_url(egui::OpenUrl::new_tab(
                    "https://github.com/cyborg-dynamics-engineering/cyder-can-utils#macos",
                ));
                Ok(())
            }
        }
    }
}

pub(crate) const APT_INSTALL_COMMAND: &str = "sudo apt install can-utils";
// Readline presents the editable command and returns it only after Enter.
const APT_TERMINAL_SCRIPT: &str = r#"if [[ -t 0 && -t 1 ]] && IFS= read -e -r -i "$1" -p '$ ' command; then
    /bin/bash -c "$command"
fi
exec "${SHELL:-/bin/bash}" -i"#;

fn open_apt_terminal(path: &OsStr) -> Result<(), String> {
    // Each terminal takes the command as separate arguments after its separator.
    let terminals = [
        ("xdg-terminal-exec", "--"),
        ("ptyxis", "--"),
        ("gnome-terminal", "--"),
        ("konsole", "-e"),
        ("x-terminal-emulator", "-e"),
        ("xterm", "-e"),
    ];
    let mut failure = None;
    for (name, separator) in terminals {
        let Some(terminal) = find_in_path(name, path) else {
            continue;
        };
        match std::process::Command::new(terminal)
            .args([
                separator,
                "/bin/bash",
                "-c",
                APT_TERMINAL_SCRIPT,
                "cydervis-install",
                APT_INSTALL_COMMAND,
            ])
            .spawn()
        {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return Ok(());
            }
            Err(error) => failure = Some(format!("{name}: {error}")),
        }
    }
    let reason = failure.unwrap_or_else(|| "No supported terminal was found.".into());
    Err(format!(
        "Could not open a terminal. {reason} Open one manually and run sudo apt install can-utils."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn apt_installer_passes_editable_prompt_to_terminal() {
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir().unwrap();
        let terminal = directory.path().join("xdg-terminal-exec");
        let capture = directory.path().join("arguments");
        assert!(open_apt_terminal(directory.path().as_os_str()).is_err());

        std::fs::write(
            &terminal,
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"${0%/*}/arguments.tmp\"\n/bin/mv \"${0%/*}/arguments.tmp\" \"${0%/*}/arguments\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&terminal, std::fs::Permissions::from_mode(0o755)).unwrap();

        open_apt_terminal(directory.path().as_os_str()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !capture.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            std::fs::read_to_string(capture).unwrap(),
            format!(
                "--\n/bin/bash\n-c\n{APT_TERMINAL_SCRIPT}\ncydervis-install\n{APT_INSTALL_COMMAND}\n"
            )
        );
    }

    #[test]
    fn path_lookup_handles_missing_tools_and_spaces() {
        let directory = std::env::temp_dir().join(format!("cyder tools {}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let tool = directory.join("candump");
        std::fs::write(&tool, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = std::env::join_paths([&directory]).unwrap();
        assert_eq!(find_in_path("candump", &path), Some(tool.clone()));
        assert!(find_in_path("cansend", &path).is_none());
        assert!(find_in_path("candump", OsStr::new("")).is_none());
        let missing = can_utils_warning_on_path(OsStr::new(""));
        assert!(missing.contains("candump, cansend") && missing.contains("Install can-utils"));
        let warning = can_utils_warning_on_path(&path);
        assert!(!warning.contains("candump") && warning.contains("cansend"));
        std::fs::remove_file(tool).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }
}
