//! The GUI, adapter scanner and CLI all use the same private server.
//! Never search PATH or the current directory for a replacement.
#[cfg(any(target_os = "macos", test))]
use std::path::Path;
use std::path::PathBuf;

pub(crate) struct Executable {
    pub path: PathBuf,
    // Keep the Windows helper alive through discovery or the managed child's exit.
    _directory: Option<tempfile::TempDir>,
}

impl Executable {
    fn checked(path: PathBuf) -> Result<Self, String> {
        if !path.is_absolute() {
            return Err("Expected an absolute path to canserver.".into());
        }
        let metadata = path
            .metadata()
            .map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
        if !metadata.is_file() {
            return Err("Expected an absolute path to a canserver executable.".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o111 == 0 {
                return Err(format!("{} is not executable.", path.display()));
            }
        }
        Ok(Self {
            path,
            _directory: None,
        })
    }

    #[cfg(any(cydervis_embedded_server, test))]
    fn embedded(bytes: &[u8]) -> Result<Self, String> {
        // A fresh private directory per child avoids sharing replaceable
        // cached executables across launches and simultaneous app versions.
        let dir = tempfile::Builder::new()
            .prefix("CyderVis-")
            .tempdir()
            .map_err(|e| format!("Cannot prepare the bundled canserver: {e}"))?;
        let path = dir.path().join("canserver.exe");
        std::fs::write(&path, bytes)
            .map_err(|e| format!("Cannot write the bundled canserver: {e}"))?;
        Ok(Self {
            path,
            _directory: Some(dir),
        })
    }
}

#[cfg(any(target_os = "macos", test))]
fn mac_helper(app: &Path) -> Result<Executable, String> {
    let contents = app
        .parent()
        .filter(|p| p.ends_with("Contents/MacOS"))
        .and_then(Path::parent)
        .ok_or(
            "Run the packaged CyderVis.app or set CYDERVIS_CANSERVER for a development build.",
        )?;
    Executable::checked(contents.join("Helpers/canserver"))
}

pub(crate) fn resolve() -> Result<Executable, String> {
    if let Some(path) = std::env::var_os("CYDERVIS_CANSERVER") {
        return Executable::checked(path.into()).map_err(|e| format!("CYDERVIS_CANSERVER: {e}"));
    }
    #[cfg(target_os = "macos")]
    {
        mac_helper(&std::env::current_exe().map_err(|e| e.to_string())?)
    }
    #[cfg(cydervis_embedded_server)]
    {
        Executable::embedded(include_bytes!(env!("CYDERVIS_BUNDLED_CANSERVER")))
    }
    #[cfg(not(any(target_os = "macos", cydervis_embedded_server)))]
    {
        Err("Use a packaged CyderVis build or set CYDERVIS_CANSERVER for development.".into())
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub fn run(args: &[std::ffi::OsString]) -> Result<(), String> {
    let server = resolve()?;
    let mut command = std::process::Command::new(&server.path);
    command.args(args);
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec().to_string())
    }
    #[cfg(windows)]
    {
        let status = command.status().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("canserver exited with {status}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_helpers_are_isolated_and_removed_on_drop() {
        let first = Executable::embedded(b"one").unwrap();
        let second = Executable::embedded(b"two").unwrap();
        let path = first.path.clone();
        assert_ne!(path, second.path);
        assert_eq!(std::fs::read(&path).unwrap(), b"one");
        drop(first);
        assert!(!path.exists());
        assert_eq!(std::fs::read(&second.path).unwrap(), b"two");
    }

    #[test]
    fn mac_helper_only_resolves_inside_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let contents = dir.path().join("App with spaces.app/Contents");
        let bin = contents.join("MacOS/cydervis");
        let helper = contents.join("Helpers/canserver");
        assert!(mac_helper(&bin).is_err());
        std::fs::create_dir_all(helper.parent().unwrap()).unwrap();
        std::fs::write(&helper, b"test").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert!(mac_helper(&bin).is_err());
            std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(mac_helper(&bin).unwrap().path, helper);
        assert!(mac_helper(&dir.path().join("cydervis")).is_err());
    }
}
