//! Persist identities, never positions in the most recent hardware scan.
use crate::{adapter_discovery::Adapter, interface_registry::RunningInterface};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
};

fn data_root() -> Result<PathBuf, String> {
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

pub(super) fn directory() -> Result<PathBuf, String> {
    Ok(data_root()?.join(if cfg!(windows) {
        "CyderVis"
    } else {
        "cydervis"
    }))
}

#[derive(Default, Clone, Deserialize, Serialize)]
#[serde(default)]
struct Data {
    selected: BTreeMap<String, String>,
    nicknames: BTreeMap<String, String>,
    interfaces: BTreeMap<String, Record>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Record {
    identity: String,
    device_name: String,
    driver: String,
    device: String,
    #[serde(default)]
    label: String,
}

#[derive(Default)]
pub(super) struct Preferences {
    data: Data,
    // Leave the file untouched if opening it failed.
    path: Option<PathBuf>,
}

impl Preferences {
    pub fn load() -> Result<Self, String> {
        let legacy = data_root()?
            .join(if cfg!(windows) { "Godot" } else { "godot" })
            .join("app_userdata/CyderVis - An Open-Source CAN Visualizer/adapter_preferences.cfg");
        Self::read(directory()?.join("adapter_preferences.json"), &legacy)
            .map_err(|err| format!("Cannot load adapter preferences. {err}"))
    }

    pub(super) fn read(path: PathBuf, legacy: &Path) -> io::Result<Self> {
        let data = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(err) if err.kind() == io::ErrorKind::NotFound => match fs::read_to_string(legacy) {
                Ok(source) => import_legacy(&source)?,
                Err(err) if err.kind() == io::ErrorKind::NotFound => Data::default(),
                Err(err) => return Err(err),
            },
            Err(err) => return Err(err),
        };
        Ok(Self {
            data,
            path: Some(path),
        })
    }

    fn update(&mut self, change: impl FnOnce(&mut Data)) -> Result<(), String> {
        let path = self
            .path
            .as_deref()
            .ok_or("Adapter preferences are unavailable.")?;
        let mut next = self.data.clone();
        change(&mut next);
        let save = || -> io::Result<()> {
            let directory = path.parent().unwrap();
            fs::create_dir_all(directory)?;
            let mut file = tempfile::NamedTempFile::new_in(directory)?;
            serde_json::to_writer_pretty(file.as_file_mut(), &next)?;
            file.persist(path)?;
            Ok(())
        };
        save().map_err(|err| format!("Cannot save {}. {err}", path.display()))?;
        self.data = next;
        Ok(())
    }

    pub fn selected(&self, driver: &str) -> Option<&str> {
        self.data.selected.get(driver).map(String::as_str)
    }

    pub fn select(&mut self, driver: &str, identity: &str) -> Result<(), String> {
        if identity.is_empty() || self.selected(driver) == Some(identity) {
            return Ok(());
        }
        self.update(|data| {
            data.selected.insert(driver.to_owned(), identity.to_owned());
        })
    }

    pub fn nickname(&self, identity: &str) -> &str {
        self.data.nicknames.get(identity).map_or("", String::as_str)
    }

    pub fn rename(&mut self, identity: &str, nickname: &str) -> Result<(), String> {
        if identity.is_empty() {
            return Err("A stable adapter identity is required.".into());
        }
        self.update(|data| {
            if nickname.trim().is_empty() {
                data.nicknames.remove(identity);
            } else {
                data.nicknames
                    .insert(identity.into(), nickname.trim().into());
            }
        })
    }

    pub fn record(&mut self, name: &str, adapter: &Adapter, driver: &str) -> Result<(), String> {
        self.update(|data| {
            data.interfaces.insert(
                name.into(),
                Record {
                    identity: adapter.identity.clone(),
                    device_name: adapter.device_name.clone(),
                    driver: driver.into(),
                    device: adapter.selector.clone(),
                    label: adapter.label.clone(),
                },
            );
        })
    }

    pub fn label(&self, identity: &str, label: &str) -> String {
        match self.nickname(identity) {
            "" => label.to_owned(),
            nickname => format!("{nickname} — {label}"),
        }
    }

    pub fn display_name(&self, interface: &RunningInterface) -> String {
        if let Some(record) = self.data.interfaces.get(&interface.name)
            && record.driver == interface.driver
            && record.device == interface.device
        {
            let label = if record.label.is_empty() {
                &record.device_name
            } else {
                &record.label
            };
            return self.label(&record.identity, label);
        }
        if interface.driver == "slcan" {
            interface.device.clone()
        } else {
            interface.name.clone()
        }
    }
}

// The previous ConfigFile used quoted strings and multiline dictionaries of
// strings. Read only those sections and leave the source file in place.
fn import_legacy(source: &str) -> Result<Data, serde_json::Error> {
    let mut data = Data::default();
    let mut section = "";
    let mut lines = source.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if line.starts_with('[') {
            section = line;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().trim_matches('"').to_owned();
        match section {
            "[selected]" => {
                data.selected.insert(key, serde_json::from_str(value)?);
            }
            "[nicknames]" => {
                data.nicknames.insert(key, serde_json::from_str(value)?);
            }
            "[interfaces]" => {
                let mut object = value.to_owned();
                while !object.ends_with('}') {
                    let Some(next) = lines.next() else { break };
                    object.push_str(next);
                }
                data.interfaces.insert(key, serde_json::from_str(&object)?);
            }
            _ => {}
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_legacy_selections_nicknames_and_service_labels_without_overwriting_them() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join("old.cfg");
        let new = dir.path().join("new/preferences.json");
        let source = r#"[selected]
gsusb="gsusb:A/0"

[nicknames]
gsusb:A/0="Powertrain bench"

[interfaces]
bench={
"device": "A/0",
"device_name": "Cyder",
"driver": "gsusb",
"identity": "gsusb:A/0"
}
"#;
        fs::write(&legacy, source).unwrap();
        let mut prefs = Preferences::read(new.clone(), &legacy).unwrap();
        assert_eq!(prefs.selected("gsusb"), Some("gsusb:A/0"));
        let mut interface = RunningInterface {
            name: "bench".into(),
            driver: "gsusb".into(),
            device: "A/0".into(),
            ..Default::default()
        };
        assert_eq!(prefs.display_name(&interface), "Powertrain bench — Cyder");
        interface.device = "B/0".into();
        assert_eq!(prefs.display_name(&interface), "bench");
        prefs.rename("gsusb:A/0", "").unwrap();
        prefs.rename("pcan:guid:abc/0", " Test bench ").unwrap();
        prefs.select("pcan", "pcan:guid:abc/0").unwrap();
        let mut prefs = Preferences::read(new, &legacy).unwrap();
        assert_eq!(prefs.nickname("gsusb:A/0"), "");
        assert_eq!(prefs.selected("pcan"), Some("pcan:guid:abc/0"));
        assert_eq!(fs::read_to_string(&legacy).unwrap(), source);
        assert!(prefs.rename("", "Test").is_err());
        prefs.path = Some(legacy.join("invalid"));
        assert!(prefs.rename("pcan:guid:abc/0", "Unsaved").is_err());
        assert_eq!(prefs.nickname("pcan:guid:abc/0"), "Test bench");
    }
}
