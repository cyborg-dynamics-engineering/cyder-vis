//! CAN interface lifecycle. Observing the available services is independent
//! of the connections used for recording, receive and transmit.
mod preferences;
mod setup;
mod workspace;
pub(crate) use workspace::Configuration;

use crate::{
    engine::Engine,
    interface_manager::{InterfaceManager, StartOptions},
    interface_registry::{InterfaceRegistry, RunningInterface, service_name},
    popup::Popup,
};
use egui::{Align, Button, Context, Label, Layout, RichText, Ui, mutex::Mutex};
use preferences::Preferences;
use setup::Setup;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

const ADD_INTERFACE: Popup = Popup::new("add-interface", [600., 276.], [405., 190.]);

#[derive(Default)]
pub struct Interfaces {
    state: Arc<Mutex<Panel>>,
}

impl Interfaces {
    pub fn check_peer(&self, engine: &mut Engine) {
        if engine.connected().is_some_and(|name| {
            self.state
                .lock()
                .services
                .iter()
                .any(|s| s.name == name && s.state != "up")
        }) {
            engine.disconnect();
        }
    }
    pub fn idle(&self) -> bool {
        let panel = self.state.lock();
        panel.status.is_empty()
            && panel.starting.is_none()
            && panel.presets.is_empty()
            && !panel.manager.busy()
            && panel
                .services
                .iter()
                .all(|s| s.state != "up" && s.state != "unavailable")
    }

    pub fn add(&self, ctx: &Context) {
        self.state.lock().add(ctx);
    }

    pub fn managing_bus(&self) -> bool {
        let panel = self.state.lock();
        panel.manager.has_servers() || panel.manager.busy() || panel.starting.is_some()
    }

    pub fn tick(&mut self, ctx: &Context, engine: &mut Engine, visible: bool) {
        self.state.lock().tick(ctx, engine, visible);
    }

    pub fn ui(&mut self, ui: &mut Ui, engine: &mut Engine) {
        self.state.lock().ui(ui, engine);
    }

    pub fn window(&mut self, ctx: &Context, engine: &mut Engine) {
        {
            let mut panel = self.state.lock();
            for error in panel.warnings.drain(..) {
                engine.error(error);
            }
            if !panel.setup.open {
                return;
            }
        }
        // A viewport can keep its callback even after the app has exited.
        // Never let it extend the lifetime of our managed CAN servers.
        let state = Arc::downgrade(&self.state);
        ADD_INTERFACE.show(ctx, "Add interface", move |ui, close| {
            state
                .upgrade()
                .is_some_and(|panel| panel.lock().draw_setup(ui, close))
        });
    }
}

#[derive(Default)]
struct Panel {
    registry: InterfaceRegistry,
    manager: InterfaceManager,
    setup: Setup,
    presets: Vec<workspace::Preset>,
    preferences: Preferences,
    services: Vec<RunningInterface>,
    stopped: HashSet<String>,
    starting: Option<(String, Instant)>,
    next_poll: Option<Instant>,
    status: String,
    warnings: Vec<String>,
}

impl Panel {
    fn tick(&mut self, ctx: &Context, engine: &mut Engine, visible: bool) {
        if self.next_poll.is_none() {
            match Preferences::load() {
                Ok(prefs) => self.preferences = prefs,
                Err(error) => engine.error(error),
            }
        }
        let now = Instant::now();
        if self.next_poll.is_none_or(|next| now >= next) {
            let services = self.registry.snapshot(engine.runtime());
            self.update(services);
            if engine.connected().is_some_and(|name| {
                self.services
                    .iter()
                    .any(|s| s.name == name && s.state != "up")
            }) {
                engine.disconnect();
            }
            if let Some(outcome) = self.manager.poll() {
                match outcome {
                    Ok(()) => {
                        self.setup.create_virtual = false;
                        self.status = "Interface operation complete.".into();
                    }
                    Err(error) => {
                        self.starting = None;
                        self.status = error.clone();
                        engine.error(error);
                    }
                }
            }
            if let Some((name, since)) = &self.starting {
                let state = self
                    .services
                    .iter()
                    .find(|s| s.name == *name)
                    .map(|s| s.state.as_str());
                if state == Some("up") {
                    self.status = format!("{name} is running.");
                    self.starting = None;
                } else if state == Some("unavailable") && !self.manager.busy() {
                    // The interface already has a specific explanation in the list.
                    self.status.clear();
                    self.starting = None;
                } else if !self.manager.busy() && since.elapsed() >= Duration::from_secs(15) {
                    self.status = format!(
                        "{name} has not appeared in the running interface list. Check the adapter and service."
                    );
                    self.starting = None;
                }
            }
            self.next_poll = Some(now + Duration::from_millis(500));
        }
        if visible
            || self.setup.open
            || self.starting.is_some()
            || self.manager.busy()
            || engine.connected().is_some()
            || self.manager.has_servers()
        {
            ctx.request_repaint_after(self.next_poll.unwrap().saturating_duration_since(now));
        }
    }

    fn update(&mut self, mut services: Vec<RunningInterface>) {
        // A child that we have already waited on may still occur in the last
        // registry snapshot. Do not let that stale entry block a restart.
        self.stopped
            .retain(|name| services.iter().any(|s| s.name == *name));
        services.retain(|s| !self.stopped.contains(&s.name));
        #[cfg(target_os = "macos")]
        for service in &mut services {
            self.manager.identify(service);
        }
        fn key(s: &RunningInterface) -> (&str, &str, &str, &str) {
            (&s.name, &s.driver, &s.device, &s.state)
        }
        if !services.iter().map(key).eq(self.services.iter().map(key)) {
            self.setup.services_changed(&services);
        }
        self.services = services;
    }

    fn start(&mut self) -> Result<(), String> {
        let driver = self.setup.driver;
        let bitrate = self.setup.bitrate;
        let create = self.setup.create_virtual;
        let name = if create {
            let name = next_virtual_name(Path::new("/sys/class/net"));
            self.manager.start(StartOptions {
                interface: &name,
                bitrate,
                virtual_bus: true,
                create: true,
                driver,
                channel: &name,
                log: Path::new(""),
            })?;
            name
        } else {
            let adapter = self
                .setup
                .adapter()
                .ok_or("Choose an available adapter first.")?;
            if let Err(err) = self.preferences.select(driver, &adapter.identity) {
                self.warnings.push(err);
            }
            let mut name = adapter.selector.clone();
            let mut log = PathBuf::new();
            if cfg!(any(windows, target_os = "macos")) {
                let mut occupied = self
                    .services
                    .iter()
                    .map(|s| s.name.clone())
                    .collect::<Vec<_>>();
                occupied.extend(self.manager.owned_names());
                let display_name = match self.preferences.nickname(&adapter.identity) {
                    "" => &adapter.device_name,
                    nickname => nickname,
                };
                #[cfg(target_os = "macos")]
                occupied.push("auto".into());
                name = service_name(display_name, &adapter.identity, &occupied);
                #[cfg(target_os = "macos")]
                name.make_ascii_lowercase();
                let directory = crate::local_data::directory()?;
                std::fs::create_dir_all(&directory)
                    .map_err(|err| format!("Cannot create {}. {err}", directory.display()))?;
                log = directory.join(format!("canserver_{name}.log"));
            }
            #[cfg(windows)]
            let resume = self.setup.resume_service(&self.services);
            #[cfg(not(windows))]
            let resume: Option<&str> = None;
            if let Some(existing) = resume {
                #[cfg(windows)]
                self.manager.set_up(existing, true, Some(bitrate))?;
                name = existing.to_owned();
            } else {
                self.manager.start(StartOptions {
                    interface: &name,
                    bitrate,
                    virtual_bus: driver == "socketcan" && name.starts_with("vcan"),
                    create: false,
                    driver,
                    channel: &adapter.selector,
                    log: &log,
                })?;
            }
            if cfg!(any(windows, target_os = "macos"))
                && let Err(err) = self.preferences.record(&name, adapter, driver)
            {
                self.warnings.push(err);
            }
            name
        };
        self.stopped.remove(&name);
        self.status = format!("Starting {name}…");
        self.starting = Some((name, Instant::now()));
        self.setup.open = false;
        Ok(())
    }

    fn stop(&mut self, engine: &mut Engine, name: &str) -> Result<(), String> {
        if engine.connected() == Some(name) {
            engine.disconnect();
        }
        let owned = self.manager.owns(name);
        self.manager.stop_named(name)?;
        if owned {
            self.stopped.insert(name.into());
            if let Some(index) = self.services.iter().position(|s| s.name == name) {
                self.setup
                    .stopped(&self.services.remove(index), &self.preferences);
            }
            self.status = format!("{name} stopped.");
        } else {
            self.status = format!("Stopping {name}…");
        }
        Ok(())
    }

    fn add(&mut self, ctx: &Context) {
        if self.setup.open {
            ADD_INTERFACE.focus(ctx);
        } else {
            self.setup.open();
        }
    }

    fn ui(&mut self, ui: &mut Ui, engine: &mut Engine) {
        let active = self.services.iter().filter(|s| s.state == "up").count();
        ui.horizontal(|ui| {
            ui.strong("CAN interfaces");
            ui.weak(format!("{active} running"));
            self.preset_menu(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Add interface…").clicked() {
                    self.add(ui.ctx());
                }
            });
        });
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        ui.add_space(4.0);
        let busy = self.manager.busy();
        let mut stop = None;
        let bitrate_width = if self.services.iter().any(|s| s.fd.is_some()) {
            224.
        } else {
            155.
        };
        let width = (ui.available_width() - 347. - bitrate_width).max(145.);
        egui::ScrollArea::both()
            .id_salt("interfaces-table")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("can-interfaces")
                    .striped(true)
                    .min_row_height(30.)
                    .spacing([16., 4.])
                    .show(ui, |ui| {
                        for (label, w) in [
                            ("Interface", width),
                            ("Bitrate", bitrate_width),
                            ("Bus load", 80.),
                            ("Connection", 100.),
                            ("Actions", 70.),
                        ] {
                            let text = RichText::new(label).strong();
                            ui.add_sized([w, 25.], Label::new(text).halign(Align::Min));
                        }
                        ui.end_row();
                        for service in self.services.iter().filter(|s| s.state == "up") {
                            let name = self.preferences.display_name(service);
                            let external =
                                cfg!(target_os = "macos") && !self.manager.owns(&service.name);
                            if service_row(ui, engine, service, &name, width, busy, external) {
                                stop = Some(service.name.clone());
                            }
                            ui.end_row();
                        }
                    });
                if active == 0 && !self.services.iter().any(|s| s.state == "unavailable") {
                    ui.add_space(8.);
                    ui.weak("Use Add interface… to start a CAN interface.");
                }
                for s in self.services.iter().filter(|s| s.state == "unavailable") {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("Can’t use {}. {}", s.name, s.error),
                    );
                }
            });
        if let Some(name) = stop
            && let Err(err) = self.stop(engine, &name)
        {
            engine.error(err);
        }
    }

    // Discovery and Start belong to this viewport, which may be visible while
    // the compositor has stopped delivering redraws to the main window.
    fn draw_setup(&mut self, ui: &mut Ui, close: bool) -> bool {
        if close || !self.setup.open {
            self.setup.open = false;
            return false;
        }
        self.setup.poll(&self.services, &self.preferences);
        let busy = self.manager.busy() || self.starting.is_some();
        let start = egui::ScrollArea::vertical()
            .show(ui, |ui| {
                self.setup
                    .ui(ui, &self.services, &mut self.preferences, busy)
            })
            .inner;
        if start && let Err(error) = self.start() {
            self.setup.status = error;
        }
        if self.setup.open {
            let interval = if self.setup.discovery.scanning() {
                50
            } else {
                500
            };
            ui.ctx()
                .request_repaint_after(Duration::from_millis(interval));
        }
        self.setup.open
    }
}

fn service_row(
    ui: &mut Ui,
    engine: &mut Engine,
    service: &RunningInterface,
    name: &str,
    width: f32,
    busy: bool,
    external: bool,
) -> bool {
    let description = format!(
        "{name}\n{}\n{} · {}\n{}",
        service.name, service.driver, service.device, service.error
    );
    ui.add_sized([width, 26.], Label::new(name).halign(Align::Min).truncate())
        .on_hover_text(description.trim());
    if service.driver == "socketcan" && service.name.starts_with("vcan") && service.bitrate == 0 {
        let (mode, hint) = if service.fd.is_some() {
            (
                "Virtual CAN · FD receive only",
                "Virtual CAN has no fixed bitrate. You can send and receive classic CAN messages and receive CAN FD messages.",
            )
        } else {
            ("Virtual CAN · classic", "Virtual CAN has no fixed bitrate.")
        };
        ui.label(mode).on_hover_text(hint);
    } else if let Some(rates) = service.fd {
        let label = if rates.known() {
            format!("FD {} / {} bit/s", rates.nominal, rates.data)
        } else {
            "FD · rates unknown".into()
        };
        let mode = if service.fd_tx {
            label
        } else {
            format!("{label} · RX only")
        };
        ui.label(mode).on_hover_text(
            "Mixed classic and FD. TX requires FD mode, verified nominal/data bitrates and a writable controller."
        );
    } else {
        let rate = if service.bitrate == 0 {
            "—".into()
        } else {
            format!("{} bit/s", service.bitrate)
        };
        ui.label(format!("Classic · {rate}")).on_hover_text(if cfg!(windows){
            "Windows service protocol v1 does not carry CAN FD."
        }else if cfg!(target_os = "macos") {
            "Cyder CAN Utils on macOS supports classic CAN."
        }else{
            "Configure FD mode and both bitrates on a supported SocketCAN interface before connecting."
        });
    }
    let load = service
        .bus_load
        .map_or_else(|| "—".into(), |load| format!("{load:.2}%"));
    ui.monospace(load).on_hover_text(
        "Estimated bus loading over the last second, including traffic from other clients.",
    );
    let current = engine.connected() == Some(service.name.as_str());
    let other = engine.peer_name.as_deref() == Some(service.name.as_str());
    let button =
        Button::new(if current { "Disconnect" } else { "Connect" }).min_size(egui::vec2(96., 24.));
    if ui
        .add_enabled(!other && (current || engine.connected().is_none()), button)
        .on_disabled_hover_text(if other {
            "In use on the other bus."
        } else {
            "Disconnect the current interface first."
        })
        .clicked()
    {
        if current {
            engine.disconnect();
        } else if let Err(err) = engine.connect(&service.name) {
            engine.error(err);
        }
    }
    if external {
        ui.weak("External")
            .on_hover_text("Stop this canserver where you started it.");
        return false;
    }
    ui.add_enabled(
        !other && !busy,
        Button::new("Stop").min_size(egui::vec2(68., 24.)),
    )
    .on_hover_text("Disconnect and stop this interface. Other interfaces keep running.")
    .clicked()
}

fn next_virtual_name(directory: &Path) -> String {
    (0..)
        .map(|index| format!("vcan{index}"))
        .find(|name| !directory.join(name).exists())
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::popup::testing::{child_frame, press};

    fn service(name: &str, state: &str) -> RunningInterface {
        RunningInterface {
            name: name.into(),
            driver: "gsusb".into(),
            device: "A/0".into(),
            bitrate: 500_000,
            bus_load: Some(12.5),
            state: state.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_stale_snapshot_cannot_restore_a_stopped_service() {
        let mut panel = Panel::default();
        let old = service("old", "up");
        let other = service("other", "up");
        panel.stopped.insert(old.name.clone());
        panel.update(vec![old.clone(), other.clone()]);
        panel.update(vec![old.clone(), other.clone()]);
        assert_eq!(panel.services.len(), 1);
        assert_eq!(panel.services[0].name, "other");
        panel.update(vec![other]);
        assert!(panel.stopped.is_empty());
        panel.update(vec![old]);
        assert_eq!(panel.services[0].name, "old");
    }

    #[test]
    fn virtual_bus_name_fills_first_gap() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("vcan0")).unwrap();
        std::fs::create_dir(dir.path().join("vcan2")).unwrap();
        assert_eq!(next_virtual_name(dir.path()), "vcan1");
    }

    #[test]
    fn native_setup_polls_and_handles_input_without_a_root_redraw() {
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        let mut engine = Engine::new().unwrap();
        let mut interfaces = Interfaces::default();
        {
            let mut panel = interfaces.state.lock();
            // Skip the background service registry. SocketCAN discovery only
            // reads sysfs on Linux and reports an unsupported driver on Windows.
            panel.next_poll = Some(Instant::now() + Duration::from_secs(30));
            panel.setup.open = true;
            panel.setup.discovery.start("socketcan");
        }
        let root = ctx.run(egui::RawInput::default(), |ctx| {
            // Switching to another tab must not close Add interface.
            interfaces.tick(ctx, &mut engine, false);
            interfaces.window(ctx, &mut engine);
        });
        let id = egui::ViewportId::from_hash_of("add-interface");
        let viewport = &root.viewport_output[&id];
        assert!(viewport.class == egui::ViewportClass::Deferred);
        assert_eq!(viewport.builder.title.as_deref(), Some("Add interface"));
        let child = |events, close| child_frame(&ctx, &root, id, events, close);
        let deadline = Instant::now() + Duration::from_secs(5);
        while interfaces.state.lock().setup.discovery.scanning() {
            assert!(Instant::now() < deadline);
            child(vec![], false);
            std::thread::sleep(Duration::from_millis(1));
        }
        press("Cancel", |events| child(events, false));
        assert!(!interfaces.state.lock().setup.open);
        interfaces.state.lock().setup.open = true;
        child(vec![], true);
        assert!(!interfaces.state.lock().setup.open);
    }

    #[test]
    fn rendering_shows_only_up_interfaces_and_keeps_other_services_for_restart() {
        let mut panel = Panel::default();
        panel.update(vec![
            service("Powertrain", "up"),
            RunningInterface {
                fd: Some(crate::fd::Rates {
                    nominal: 500_000,
                    data: 2_000_000,
                }),
                fd_tx: true,
                ..service("Mixed", "up")
            },
            RunningInterface {
                fd: Some(Default::default()),
                ..service("Virtual", "up")
            },
            RunningInterface {
                driver: "socketcan".into(),
                bitrate: 0,
                fd: Some(Default::default()),
                ..service("vcan0", "up")
            },
            service("Stopped", "down"),
            service("Failed", "faulted"),
            service("Removed", "disconnected"),
        ]);
        let mut engine = Engine::new().unwrap();
        let ctx = Context::default();
        let render = |panel: &mut Panel, engine: &mut Engine| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(830., 325.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| panel.ui(ui, engine));
                },
            )
        };
        render(&mut panel, &mut engine);
        let output = render(&mut panel, &mut engine);
        let labels = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect::<Vec<_>>();
        for text in [
            "Powertrain",
            "Classic · 500000 bit/s",
            "FD 500000 / 2000000 bit/s",
            "FD · rates unknown · RX only",
            "Virtual CAN · FD receive only",
            "12.50%",
            "Connect",
            if cfg!(target_os = "macos") {
                "External"
            } else {
                "Stop"
            },
            "Add interface…",
        ] {
            assert!(labels.contains(&text), "missing {text} in {labels:?}");
        }
        #[cfg(target_os = "macos")]
        assert!(!labels.contains(&"Stop"));
        for text in ["Stopped", "Failed", "Removed"] {
            assert!(!labels.contains(&text));
        }
        assert_eq!(panel.services.len(), 7);
    }
}
