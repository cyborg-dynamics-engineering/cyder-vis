use super::preferences::Preferences;
use crate::{
    adapter_discovery::{Adapter, AdapterDiscovery},
    interface_registry::RunningInterface,
};
use egui::{Button, ComboBox, DragValue, TextEdit, Ui};

pub(super) struct Setup {
    pub open: bool,
    pub driver: &'static str,
    pub bitrate: u32,
    pub create_virtual: bool,
    pub discovery: AdapterDiscovery,
    pub status: String,
    adapters: Vec<Adapter>,
    selected: Option<usize>,
    nickname: String,
    refresh_pending: bool,
    reuse_after_stop: bool,
    pub(super) requested: Option<(String, String)>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            driver: if cfg!(any(windows, target_os = "macos")) {
                "gsusb"
            } else {
                "socketcan"
            },
            bitrate: 1_000_000,
            open: false,
            create_virtual: false,
            discovery: AdapterDiscovery::default(),
            status: String::new(),
            adapters: Vec::new(),
            selected: None,
            nickname: String::new(),
            refresh_pending: false,
            reuse_after_stop: false,
            requested: None,
        }
    }
}

impl Setup {
    pub fn open(&mut self) {
        self.open = true;
        self.status.clear();
        if !std::mem::take(&mut self.reuse_after_stop) {
            self.refresh();
        }
    }

    fn refresh(&mut self) {
        self.reuse_after_stop = false;
        if self.discovery.scanning() {
            // Never apply the previous driver's results after changing the dropdown.
            self.refresh_pending = true;
        } else {
            self.discovery.start(self.driver);
        }
    }

    pub fn poll(&mut self, services: &[RunningInterface], preferences: &Preferences) {
        if let Some(result) = self.discovery.poll() {
            if std::mem::take(&mut self.refresh_pending) {
                self.refresh();
                return;
            }
            match result {
                Ok(adapters) => {
                    self.accept(adapters, services, preferences);
                    self.status.clear();
                }
                Err(err) => {
                    self.adapters.clear();
                    self.selected = None;
                    self.nickname.clear();
                    self.status = err;
                }
            }
        }
    }

    pub fn adapter(&self) -> Option<&Adapter> {
        self.selected.and_then(|index| self.adapters.get(index))
    }

    fn accept(
        &mut self,
        adapters: Vec<Adapter>,
        services: &[RunningInterface],
        preferences: &Preferences,
    ) {
        let previous = self.adapter().map(|a| &a.identity).cloned();
        let saved = previous
            .as_deref()
            .filter(|id| !id.is_empty())
            .or_else(|| preferences.selected(self.driver));
        self.adapters = adapters;
        let requested = &self.requested;
        let mut candidates = self.adapters.iter().enumerate().filter(|(index, adapter)| {
            !self.is_running(*index, services)
                && match requested {
                    Some((identity, device)) if identity.is_empty() => adapter.selector == *device,
                    Some((identity, _)) => adapter.identity == *identity,
                    None => saved.map_or(adapter.available, |id| id == adapter.identity),
                }
        });
        let first = candidates.next().map(|(index, _)| index);
        // Never substitute another adapter for a missing persistent identity.
        self.selected = if candidates.next().is_none() {
            first
        } else {
            None
        };
        if previous.as_deref() != self.adapter().map(|a| a.identity.as_str()) {
            self.update_nickname(preferences);
        }
    }

    fn update_nickname(&mut self, preferences: &Preferences) {
        self.nickname = self
            .adapter()
            .map_or_else(String::new, |a| preferences.nickname(&a.identity).into());
    }

    pub fn services_changed(&mut self, services: &[RunningInterface]) {
        if self.selected.is_some_and(|i| self.is_running(i, services)) {
            self.selected = None;
            self.nickname.clear();
        }
        self.reuse_after_stop = false;
        // A service can select a channel automatically. Re-probe hardware too.
        if self.open {
            self.refresh();
        }
    }

    pub fn stopped(&mut self, stopped: &RunningInterface, preferences: &Preferences) {
        if !stopped.driver.eq_ignore_ascii_case(self.driver) {
            return;
        }
        let Some(index) = self
            .adapters
            .iter()
            .enumerate()
            .position(|(index, _)| self.matches_device(index, &stopped.device))
        else {
            return;
        };
        let adapter = &mut self.adapters[index];
        adapter.available = true;
        adapter.reason.clear();
        self.requested = None;
        self.selected = Some(index);
        self.update_nickname(preferences);
        // The child has already exited. Avoid re-probing its just-released
        // channel when immediately reopening the dialog to restart it.
        self.reuse_after_stop = !self.discovery.scanning();
        if self.discovery.scanning() {
            self.refresh_pending = true;
        }
    }

    fn matches_device(&self, index: usize, device: &str) -> bool {
        let device = device.trim().trim_start_matches(r"\\.\");
        if device.is_empty() || device.eq_ignore_ascii_case("auto") {
            return false;
        }
        let matches = |s: &str| {
            s.trim()
                .trim_start_matches(r"\\.\")
                .eq_ignore_ascii_case(device)
        };
        let adapter = &self.adapters[index];
        if matches(&adapter.selector) {
            return true;
        }
        // Bare USB addresses/serials may refer to several independent channels.
        adapter.aliases.iter().any(|s| matches(s))
            && !self.adapters.iter().enumerate().any(|(other, a)| {
                other != index && (matches(&a.selector) || a.aliases.iter().any(|s| matches(s)))
            })
    }

    fn service<'a>(
        &self,
        index: usize,
        services: &'a [RunningInterface],
    ) -> Option<&'a RunningInterface> {
        services
            .iter()
            .filter(|s| {
                s.driver.eq_ignore_ascii_case(self.driver) && self.matches_device(index, &s.device)
            })
            .max_by_key(|s| s.state == "up")
    }

    fn is_running(&self, index: usize, services: &[RunningInterface]) -> bool {
        self.service(index, services)
            .is_some_and(|s| s.state == "up")
    }

    #[cfg(windows)]
    pub fn resume_service<'a>(&self, services: &'a [RunningInterface]) -> Option<&'a str> {
        self.service(self.selected?, services)
            .filter(|s| s.state != "up")
            .map(|s| s.name.as_str())
    }

    fn blocked<'a>(&'a self, services: &[RunningInterface], busy: bool) -> Option<&'a str> {
        if busy {
            Some("Waiting for the current interface operation.")
        } else if self.create_virtual {
            None
        } else if self.discovery.scanning() {
            Some("Scanning adapters…")
        } else if self.selected.is_some_and(|i| self.is_running(i, services)) {
            Some("The interface is already up.")
        } else if let Some(adapter) = self.adapter() {
            (!adapter.available).then_some(adapter.reason.as_str())
        } else {
            Some("Choose an available adapter first.")
        }
    }

    fn adapter_list(
        &mut self,
        ui: &mut Ui,
        services: &[RunningInterface],
        prefs: &mut Preferences,
    ) {
        let scanning = self.discovery.scanning();
        let serial = self.driver == "slcan";
        let placeholder = if scanning {
            "Scanning…"
        } else if self.adapters.is_empty() {
            if serial {
                "No serial ports found"
            } else {
                "No adapters found"
            }
        } else if prefs.selected(self.driver).is_some() {
            "Saved adapter unavailable. Choose an adapter…"
        } else if serial {
            "Choose a serial port…"
        } else {
            "Choose an adapter…"
        };
        let title = self.adapter().map_or_else(
            || placeholder.into(),
            |a| prefs.label(&a.identity, &a.label),
        );
        let mut selection = self.selected;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 100.0).max(100.0);
            ui.add_enabled_ui(!scanning && !self.adapters.is_empty(), |ui| {
                ComboBox::from_id_salt("adapter-list")
                    .width(width)
                    .truncate()
                    .selected_text(&title)
                    .show_ui(ui, |ui| {
                        ui.set_max_width(width);
                        for (index, a) in self.adapters.iter().enumerate() {
                            let label = prefs.label(&a.identity, &a.label);
                            let reason = if self.is_running(index, services) {
                                "Already running"
                            } else if !a.available {
                                a.reason.as_str()
                            } else {
                                ""
                            };
                            let text = if reason.is_empty() {
                                label.clone()
                            } else {
                                format!("{label} [{reason}]")
                            };
                            let response = ui.add_enabled(
                                a.available && reason.is_empty(),
                                Button::selectable(selection == Some(index), text).truncate(),
                            );
                            if response.clicked() {
                                selection = Some(index);
                            }
                            response
                                .on_hover_text(&label)
                                .on_disabled_hover_text(format!("{label}\n{reason}"));
                        }
                    })
                    .response
                    .on_hover_text(&title);
            });
            if ui
                .add_enabled(
                    !scanning,
                    Button::new(if scanning { "Scanning…" } else { "Refresh" }),
                )
                .clicked()
            {
                self.refresh();
            }
        });
        if selection != self.selected {
            self.requested = None;
            self.selected = selection;
            self.update_nickname(prefs);
            self.status.clear();
            if let Some(adapter) = self.adapter()
                && let Err(err) = prefs.select(self.driver, &adapter.identity)
            {
                self.status = err;
            }
        }
    }

    fn nickname_ui(&mut self, ui: &mut Ui, prefs: &mut Preferences) {
        let can_name =
            !self.discovery.scanning() && self.adapter().is_some_and(|a| !a.identity.is_empty());
        ui.add_enabled_ui(can_name, |ui| {
            ui.horizontal(|ui| {
                let edit = ui.add(
                    TextEdit::singleline(&mut self.nickname)
                        .char_limit(80)
                        .hint_text("Adapter nickname")
                        .desired_width((ui.available_width() - 108.0).max(100.0)),
                );
                let submit = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("Save name").clicked() || submit)
                    && let Some(adapter) = self.adapter()
                {
                    self.status = match prefs.rename(&adapter.identity, &self.nickname) {
                        Ok(()) => {
                            self.update_nickname(prefs);
                            "Nickname saved. Clear the name and save to remove it.".into()
                        }
                        Err(err) => err,
                    };
                }
            });
        });
        if let Some(adapter) = self.adapter() {
            ui.weak(&adapter.identity_note);
        }
    }

    /// Return true only on a click on the enabled Start button.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        services: &[RunningInterface],
        prefs: &mut Preferences,
        busy: bool,
    ) -> bool {
        ui.horizontal_wrapped(|ui| {
            if cfg!(any(windows, target_os = "macos")) {
                ui.label("Driver");
                let previous = self.driver;
                ComboBox::from_id_salt("can-driver")
                    .selected_text(self.driver)
                    .show_ui(ui, |ui| {
                        for driver in ["gsusb", "slcan"]
                            .into_iter()
                            .chain(cfg!(windows).then_some("pcan"))
                        {
                            ui.selectable_value(&mut self.driver, driver, driver);
                        }
                    });
                if previous != self.driver {
                    self.requested = None;
                    self.adapters.clear();
                    self.selected = None;
                    self.nickname.clear();
                    self.status.clear();
                    self.refresh();
                }
                ui.separator();
            } else {
                ui.checkbox(&mut self.create_virtual, "Create virtual CAN");
            }
            let virtual_bus = self.create_virtual
                || self
                    .adapter()
                    .is_some_and(|a| self.driver == "socketcan" && a.selector.starts_with("vcan"));
            ui.add_enabled_ui(!virtual_bus, |ui| {
                ui.label("Bitrate");
                ui.add(
                    DragValue::new(&mut self.bitrate)
                        .speed(1000)
                        .range(1..=1_000_000)
                        .suffix(" bit/s"),
                );
            });
        });
        ui.add_space(6.0);
        if self.create_virtual {
            ui.label("Start creates the next available vcan interface.");
        } else {
            self.adapter_list(ui, services, prefs);
            if matches!(self.driver, "gsusb" | "pcan") {
                self.nickname_ui(ui, prefs);
            }
        }
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let reason = self.blocked(services, busy);
            let start = ui
                .add_enabled(
                    reason.is_none(),
                    Button::new("Start").min_size(egui::vec2(100., 27.)),
                )
                .on_disabled_hover_text(reason.unwrap_or_default())
                .clicked();
            if ui.button("Cancel").clicked() {
                self.open = false;
            }
            start && self.open
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(selector: &str, aliases: &[&str]) -> Adapter {
        Adapter {
            selector: selector.into(),
            device_name: selector.into(),
            label: selector.into(),
            aliases: aliases.iter().map(|s| s.to_string()).collect(),
            identity: format!("gsusb:{selector}"),
            identity_note: String::new(),
            available: true,
            reason: String::new(),
        }
    }

    fn service(device: &str, state: &str) -> RunningInterface {
        RunningInterface {
            name: "manual_service".into(),
            driver: "gsusb".into(),
            device: device.into(),
            state: state.into(),
            ..Default::default()
        }
    }

    #[test]
    fn workspace_waits_for_the_requested_adapter_across_rescans() {
        let mut setup = Setup {
            driver: "gsusb",
            requested: Some(("gsusb:SERIAL/0".into(), "SERIAL/0".into())),
            ..Default::default()
        };
        let prefs = Preferences::default();
        for _ in 0..2 {
            setup.accept(vec![adapter("OTHER/0", &[])], &[], &prefs);
            assert!(setup.adapter().is_none());
        }
        setup.accept(vec![adapter("SERIAL/0", &[])], &[], &prefs);
        assert_eq!(setup.adapter().unwrap().selector, "SERIAL/0");
    }

    #[test]
    fn persistent_selection_follows_serial_without_substitution() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("names.json");
        let legacy = root.path().join("absent");
        let mut prefs = Preferences::read(file.clone(), &legacy).unwrap();
        let mut setup = Setup {
            driver: "gsusb",
            ..Default::default()
        };
        let a = adapter("SERIAL/0", &[]);
        let b = adapter("OTHER/0", &[]);
        setup.accept(vec![a.clone(), b.clone()], &[], &prefs);
        assert!(setup.adapter().is_none());
        prefs.select("gsusb", &a.identity).unwrap();
        prefs.rename(&a.identity, "Powertrain").unwrap();
        let prefs = Preferences::read(file, &legacy).unwrap();
        setup.accept(vec![b.clone(), a.clone()], &[], &prefs);
        assert_eq!(setup.selected, Some(1));
        assert_eq!(setup.nickname, "Powertrain");
        setup.accept(vec![b], &[], &prefs);
        assert!(setup.adapter().is_none());
        assert!(setup.blocked(&[], false).is_some());
        setup.accept(vec![a], &[service("SERIAL/0", "up")], &prefs);
        assert!(setup.adapter().is_none());
    }

    #[test]
    fn only_unambiguous_external_device_selectors_block_the_channel() {
        let a = adapter("SERIAL/0", &["SERIAL", "001:002", "001:002/0"]);
        let mut setup = Setup {
            driver: "gsusb",
            adapters: vec![a, adapter("OTHER/0", &["OTHER"])],
            selected: Some(0),
            ..Default::default()
        };
        for id in ["SERIAL/0", "serial", "001:002/0", "001:002"] {
            let services = [service("SERIAL/0", "down"), service(id, "up")];
            assert!(setup.is_running(0, &services));
            assert!(!setup.is_running(1, &services));
            assert_eq!(
                setup.blocked(&services, false),
                Some("The interface is already up.")
            );
        }
        setup.adapters[1] = adapter("SERIAL/1", &["SERIAL", "001:002"]);
        for id in ["SERIAL", "001:002", "auto", ""] {
            let services = [service(id, "up")];
            assert!(!setup.is_running(0, &services) && !setup.is_running(1, &services));
        }
        let services = [service("SERIAL/1", "up")];
        assert!(!setup.is_running(0, &services) && setup.is_running(1, &services));
        for (driver, id, alias) in [
            ("slcan", "COM7", r"\\.\com7"),
            ("pcan", "USBBUS1", "usbbus1"),
        ] {
            setup.driver = driver;
            setup.adapters = vec![adapter(id, &[])];
            let mut running = service(alias, "up");
            running.driver = driver.into();
            assert!(setup.is_running(0, &[running]));
        }
    }

    #[test]
    fn busy_and_stopped_adapters_follow_service_state() {
        let prefs = Preferences::default();
        let mut setup = Setup {
            driver: "gsusb",
            ..Default::default()
        };
        let mut busy = adapter("A/0", &[]);
        busy.available = false;
        busy.reason = "In use by another server".into();
        let free = adapter("B/0", &[]);
        setup.accept(
            vec![busy.clone(), free.clone()],
            &[service("auto", "up")],
            &prefs,
        );
        assert_eq!(setup.selected, Some(1));
        setup.services_changed(&[service("B/0", "up")]);
        assert!(setup.selected.is_none());
        setup.selected = Some(0);
        assert_eq!(setup.blocked(&[], false), Some("In use by another server"));
        setup.stopped(&service("A/0", "up"), &prefs);
        setup.open();
        assert!(!setup.discovery.scanning());
        assert_eq!(setup.selected, Some(0));
        assert!(setup.blocked(&[], false).is_none());
        for state in ["down", "disconnected", "faulted"] {
            assert!(setup.blocked(&[service("A/0", state)], false).is_none());
        }
    }

    #[test]
    fn picking_virtual_can_ignores_previous_physical_selection() {
        let setup = Setup {
            driver: "socketcan",
            create_virtual: true,
            adapters: vec![adapter("can0", &[])],
            selected: Some(0),
            ..Default::default()
        };
        let mut running = service("can0", "up");
        running.driver = "socketcan".into();
        assert!(setup.blocked(&[running], false).is_none());
        assert!(setup.blocked(&[], true).is_some());
    }
}
