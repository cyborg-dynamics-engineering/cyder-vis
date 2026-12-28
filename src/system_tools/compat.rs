//! Compatibility checks for explicit external canserver overrides.
use super::InstallPrompt;
use semver::Version;
use std::{
    io::{Read, Seek},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

// Stable versions in ascending order. Packaging verifies the last entry.
const COMPATIBLE: &str = include_str!("../../packaging/cyder-can-utils-versions.txt");

fn recommended() -> &'static str {
    COMPATIBLE
        .lines()
        .next_back()
        .expect("at least one compatible release")
}

pub(super) fn download_url() -> String {
    format!(
        "https://github.com/cyborg-dynamics-engineering/cyder-can-utils/releases/tag/v{}",
        recommended()
    )
}

pub(crate) fn invalid_override() -> InstallPrompt {
    InstallPrompt::External {
        title: "Check CYDERVIS_CANSERVER",
        message: format!(
            "CYDERVIS_CANSERVER does not point to an executable. Unset it to use the bundled server, or point it to canserver v{}.",
            recommended()
        ),
    }
}

pub(super) fn check(path: &Path) -> Option<InstallPrompt> {
    prompt(version(path, Duration::from_secs(2)))
}

fn prompt(installed: Option<Version>) -> Option<InstallPrompt> {
    let latest = Version::parse(recommended()).expect("valid compatible version");
    let supported = COMPATIBLE
        .lines()
        .map(|v| format!("v{v}"))
        .collect::<Vec<_>>()
        .join(", ");
    let Some(installed) = installed else {
        return Some(InstallPrompt::External {
            title: "Check Cyder CAN Utils",
            message: format!(
                "CyderVis couldn’t verify the external canserver version. Unset CYDERVIS_CANSERVER to use the bundled server v{latest}. Compatible versions are {supported}."
            ),
        });
    };
    if installed.cmp_precedence(&latest).is_eq() {
        return None;
    }
    if installed.cmp_precedence(&latest).is_lt() && installed.pre.is_empty() {
        return Some(InstallPrompt::External {
            title: "Update Cyder CAN Utils",
            message: format!(
                "Cyder CAN Utils v{installed} is installed. Update to v{latest} or unset CYDERVIS_CANSERVER to use the bundled server. Compatible versions are {supported}."
            ),
        });
    }
    Some(InstallPrompt::External {
        title: "Incompatible Cyder CAN Utils version",
        message: format!(
            "Cyder CAN Utils v{installed} is incompatible with CyderVis {}. Compatible versions are {supported}. Unset CYDERVIS_CANSERVER to use the bundled server or choose Check for updates… in the main menu.",
            crate::updates::VERSION
        ),
    })
}

fn version(path: &Path, timeout: Duration) -> Option<Version> {
    // Keep both a stuck process and unexpected output off the UI thread.
    // A file avoids waiting on a pipe inherited by a wrapper's children.
    let mut output = tempfile::tempfile().ok()?;
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(output.try_clone().ok()?)
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    output.rewind().ok()?;
    let mut text = String::new();
    if output.take(257).read_to_string(&mut text).ok()? > 256 {
        return None;
    }
    let value = text.trim().strip_prefix("canserver ")?;
    Version::parse(value.strip_prefix('v').unwrap_or(value)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_versions_are_stable_and_sorted() {
        let versions: Vec<_> = COMPATIBLE
            .lines()
            .map(|v| Version::parse(v).unwrap())
            .collect();
        assert!(
            versions
                .iter()
                .all(|v| v.pre.is_empty() && v.build.is_empty())
        );
        assert!(versions.windows(2).all(|v| v[0] < v[1]));
    }

    #[test]
    fn version_comparison_uses_semver_and_lists_supported_versions() {
        for version in ["0.2.4", "0.2.4+local"] {
            assert!(prompt(Some(Version::parse(version).unwrap())).is_none());
        }
        for version in ["0.1.99", "0.2.2", "0.2.3"] {
            assert!(matches!(prompt(Some(Version::parse(version).unwrap())),
                Some(InstallPrompt::External { title: "Update Cyder CAN Utils", message }) if message.contains(version) && message.contains("v0.2.4")));
        }
        for version in ["0.2.5", "0.2.10", "1.0.0", "0.2.4-rc.1"] {
            assert!(matches!(prompt(Some(Version::parse(version).unwrap())),
                Some(InstallPrompt::External { title: "Incompatible Cyder CAN Utils version", message }) if message.contains(version) && message.contains("v0.2.2, v0.2.3, v0.2.4")));
        }
        assert!(matches!(
            prompt(None),
            Some(InstallPrompt::External {
                title: "Check Cyder CAN Utils",
                ..
            })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn checks_only_version_and_handles_bad_output_and_timeout() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("canserver test");
        for (body, expected) in [
            ("echo 'canserver v0.2.3'", Some(Version::new(0, 2, 3))),
            ("echo 'canserver 0.2.3'; exit 1", None),
            ("echo 'other 0.2.3'", None),
            ("echo 'canserver not-a-version'", None),
            ("exec /bin/sleep 10", None),
        ] {
            std::fs::write(
                &path,
                format!("#!/bin/sh\n[ \"$#\" = 1 ] && [ \"$1\" = --version ] || exit 2\n{body}\n"),
            )
            .unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(version(&path, Duration::from_millis(500)), expected);
        }
    }
}
