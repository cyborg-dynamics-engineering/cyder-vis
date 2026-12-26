//! Wayland shells resolve the dock icon from the application ID. Keep the
//! portable build self-contained, without adding a menu item or a file handler.
use crate::{local_data, popup};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const ID: &str = env!("CARGO_PKG_NAME");
const HEADER: &str = "[Desktop Entry]\nX-CyderVis-Generated=true\n";

pub(super) fn register() -> io::Result<()> {
    if local_data::deb_installed() {
        return Ok(());
    }
    let home = local_data::data_root().map_err(io::Error::other)?;
    let dirs = env::var_os("XDG_DATA_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    install(&home, &env::current_exe()?, env::split_paths(&dirs))
}

fn install(home: &Path, exe: &Path, system: impl Iterator<Item = PathBuf>) -> io::Result<()> {
    let relative = format!("applications/{ID}.desktop");
    if system
        .filter(|dir| dir.is_absolute())
        .any(|dir| dir.join(&relative).exists())
    {
        return Ok(());
    }
    let entry = home.join(relative);
    let previous = match fs::symlink_metadata(&entry) {
        Ok(meta) if !meta.is_file() || meta.len() > 16384 => return Ok(()),
        Ok(_) => {
            let data = fs::read_to_string(&entry)?;
            if !data.starts_with(HEADER) {
                return Ok(());
            }
            Some(data)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };

    let icon = home.join(ID).join("icon.png");
    let content = desktop_entry(exe, &icon)?;
    if !icon.try_exists()? {
        publish(&icon, popup::ICON_PNG, false)?;
    }
    if previous.as_deref() != Some(&content) {
        publish(&entry, content.as_bytes(), previous.is_some())?;
    }
    Ok(())
}

fn publish(path: &Path, bytes: &[u8], replace: bool) -> io::Result<()> {
    let folder = path.parent().unwrap();
    fs::create_dir_all(folder)?;
    let mut file = NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    if replace {
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)?;
    }
    Ok(())
}

fn path_text(path: &Path) -> io::Result<&str> {
    path.to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("Unsupported character in desktop entry path."))
}

fn desktop_entry(exe: &Path, icon: &Path) -> io::Result<String> {
    // Desktop entries unescape string values before parsing quoted Exec
    // arguments. Percent signs in Exec would otherwise introduce field codes.
    let mut command = String::new();
    for c in path_text(exe)?.chars() {
        match c {
            '\\' | '"' | '$' | '`' => command.push('\\'),
            '%' => command.push('%'),
            _ => {}
        }
        command.push(c);
    }
    let command = command.replace('\\', r"\\");
    let icon = path_text(icon)?.replace('\\', r"\\");
    Ok(format!(
        "{HEADER}Type=Application\nName=CyderVis\nNoDisplay=true\n\
         Exec=\"{command}\"\nIcon={icon}\nStartupWMClass={ID}\nTerminal=false\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_icon_matches_the_viewport_and_follows_portable_builds() {
        let root = tempfile::tempdir().unwrap();
        let id = popup::viewport([640., 480.], [300., 200.]).app_id.unwrap();
        let path = root.path().join(format!("applications/{id}.desktop"));
        let exe = Path::new("/tmp/Cyder Vis 100%/cydervis");
        install(root.path(), exe, std::iter::empty()).unwrap();
        let entry = fs::read_to_string(&path).unwrap();
        assert!(entry.contains("Exec=\"/tmp/Cyder Vis 100%%/cydervis\""));
        assert!(entry.contains("NoDisplay=true"));
        let icon = root.path().join("cydervis/icon.png");
        assert!(entry.contains(&format!("Icon={}", icon.display())));
        assert_eq!(fs::read(&icon).unwrap(), popup::ICON_PNG);
        install(root.path(), Path::new("/opt/cydervis"), std::iter::empty()).unwrap();
        assert!(fs::read_to_string(path).unwrap().contains("/opt/cydervis"));
    }

    #[test]
    fn respects_packaged_and_user_launchers() {
        let root = tempfile::tempdir().unwrap();
        let package = tempfile::tempdir().unwrap();
        let exe = Path::new("/opt/cydervis");
        let path = "applications/cydervis.desktop";
        for directory in [package.path(), root.path()] {
            let entry = directory.join(path);
            publish(&entry, b"Custom launcher", false).unwrap();
            let dirs = if directory == package.path() {
                Some(directory.to_owned())
            } else {
                None
            };
            install(root.path(), exe, dirs.into_iter()).unwrap();
            assert_eq!(fs::read(entry).unwrap(), b"Custom launcher");
            assert!(!root.path().join("cydervis/icon.png").exists());
        }
    }

    #[test]
    fn invalid_paths_cannot_inject_another_desktop_key() {
        let bad = Path::new("/tmp/demo\nExec=unexpected");
        assert!(desktop_entry(bad, Path::new("/tmp/icon.png")).is_err());
    }
}
