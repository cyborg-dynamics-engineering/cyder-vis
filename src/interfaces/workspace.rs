//! Portable interface settings are suggestions for the local setup dialog.
//! Only discovered local adapters can be started, after an explicit user action.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Configuration {
    setup: Preset,
    interfaces: Vec<Preset>,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Preset {
    name: String,
    driver: String,
    device: String,
    identity: String,
    bitrate: u32,
    virtual_bus: bool,
    data_bitrate: Option<u32>,
}

impl Preset {
    fn driver(&self) -> Option<&'static str> {
        match self.driver.as_str() {
            "socketcan" if cfg!(target_os = "linux") => Some("socketcan"),
            "gsusb" if cfg!(any(windows, target_os = "macos")) => Some("gsusb"),
            "slcan" if cfg!(any(windows, target_os = "macos")) => Some("slcan"),
            "pcan" if cfg!(windows) => Some("pcan"),
            _ => None,
        }
    }
    fn apply(&self, setup: &mut Setup) {
        *setup = Setup::default();
        if self.bitrate != 0 {
            setup.bitrate = self.bitrate;
        }
        if let Some(driver) = self.driver() {
            setup.driver = driver;
            setup.create_virtual = self.virtual_bus;
            setup.requested = if !self.identity.is_empty() || !self.device.is_empty() {
                Some((self.identity.clone(), self.device.clone()))
            } else {
                None
            };
        }
    }
    fn summary(&self) -> String {
        let name = if self.name.is_empty() {
            &self.driver
        } else {
            &self.name
        };
        let rate = if self.virtual_bus {
            "Virtual CAN".to_owned()
        } else if let Some(data) = self.data_bitrate {
            format!("{} / {data} bit/s FD", self.bitrate)
        } else if self.bitrate == 0 {
            "Rate unknown".into()
        } else {
            format!("{} bit/s", self.bitrate)
        };
        format!("{name} · {rate}")
    }
}

impl Configuration {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.interfaces.len() > 128
            || self.setup.bitrate == 0
            || std::iter::once(&self.setup)
                .chain(&self.interfaces)
                .any(|p| {
                    p.bitrate > 1_000_000
                        || p.data_bitrate.is_some_and(|d| d > 20_000_000)
                        || !matches!(p.driver.as_str(), "socketcan" | "gsusb" | "slcan" | "pcan")
                        || (p.virtual_bus && p.driver != "socketcan")
                        || [&p.name, &p.device, &p.identity]
                            .iter()
                            .any(|s| s.len() > 512 || s.chars().any(char::is_control))
                })
        {
            return Err("Invalid workspace interface settings.".into());
        }
        Ok(())
    }
}

impl Interfaces {
    pub(crate) fn configuration(&self) -> Configuration {
        let panel = self.state.lock();
        let form = &panel.setup;
        let adapter = form.adapter();
        let (identity, device) = if form.create_virtual {
            Default::default()
        } else if let Some(a) = adapter {
            (a.identity.clone(), a.selector.clone())
        } else {
            form.requested.clone().unwrap_or_default()
        };
        let setup = Preset {
            name: device.clone(),
            driver: form.driver.into(),
            device,
            identity,
            bitrate: form.bitrate,
            virtual_bus: form.create_virtual,
            data_bitrate: None,
        };
        let mut interfaces = panel.presets.clone();
        for service in &panel.services {
            let driver = service.driver.as_str();
            if !matches!(driver, "socketcan" | "gsusb" | "slcan" | "pcan") {
                continue;
            }
            let preset = Preset {
                name: service.name.clone(),
                driver: driver.into(),
                device: if service.device.is_empty() {
                    service.name.clone()
                } else {
                    service.device.clone()
                },
                identity: if driver == "socketcan" {
                    format!("socketcan:{}", service.name)
                } else {
                    String::new()
                },
                bitrate: service.fd.map_or(service.bitrate, |fd| fd.nominal),
                virtual_bus: driver == "socketcan" && service.name.starts_with("vcan"),
                data_bitrate: service.fd.map(|fd| fd.data),
            };
            if let Some(index) = interfaces
                .iter()
                .position(|p| p.driver == preset.driver && p.name == preset.name)
            {
                interfaces[index] = preset;
            } else {
                interfaces.push(preset);
            }
        }
        Configuration { setup, interfaces }
    }
    pub(crate) fn restore_configuration(&mut self, configuration: Configuration) {
        let mut panel = self.state.lock();
        configuration.setup.apply(&mut panel.setup);
        panel.presets = configuration.interfaces;
    }
}

impl Panel {
    pub(super) fn preset_menu(&mut self, ui: &mut Ui) {
        if self.presets.is_empty() {
            return;
        }
        ui.menu_button("Workspace interfaces", |ui| {
            ui.weak("Review settings before starting an interface.");
            for preset in &self.presets {
                let label = preset.summary();
                if ui
                    .add_enabled(preset.driver().is_some(), Button::new(label))
                    .on_disabled_hover_text("This driver is unavailable on this system.")
                    .on_hover_text(format!(
                        "{} · {}\nUse these settings in Add interface.",
                        preset.driver, preset.device
                    ))
                    .clicked()
                {
                    preset.apply(&mut self.setup);
                    self.setup.open();
                    ui.close();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_as_presets_without_starting_services() {
        let interfaces = Interfaces::default();
        {
            let mut panel = interfaces.state.lock();
            panel.setup.bitrate = 250_000;
            panel.setup.requested = Some(("id-A".into(), "A".into()));
            panel.services.push(RunningInterface {
                name: "can1".into(),
                driver: "socketcan".into(),
                bitrate: 500_000,
                fd: Some(crate::fd::Rates {
                    nominal: 500_000,
                    data: 2_000_000,
                }),
                ..Default::default()
            });
        }
        let config = interfaces.configuration();
        config.validate().unwrap();
        assert_eq!(config.interfaces[0].data_bitrate, Some(2_000_000));
        let mut restored = Interfaces::default();
        restored.restore_configuration(config.clone());
        assert_eq!(restored.configuration(), config);
        let panel = restored.state.lock();
        assert!(panel.services.is_empty() && !panel.manager.busy() && panel.starting.is_none());
        assert!(!panel.setup.open && panel.setup.adapter().is_none());
    }
}
