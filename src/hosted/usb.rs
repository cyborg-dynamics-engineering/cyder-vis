//! Browser-owned adapter. USB permissions and transfers live in gs-usb.js.
//! Neither files nor saved layouts can arm or restore a transmit session.
use super::*;
use crate::provenance::{Event, Source};
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Usb {
    available: bool,
    connecting: bool,
    bitrate: usize,
    rx: usize,
    tx: usize,
}

const RATES: [u32; 9] = [500, 1000, 800, 250, 125, 100, 50, 20, 10];

#[wasm_bindgen]
impl Workspace {
    pub fn usb_available(&mut self, available: bool) {
        self.usb.available = available;
    }
    pub fn usb_connected(&mut self, device: String) -> Result<(), String> {
        if self.demonstration_active() {
            return Err("Stop demonstration before connecting USB.".into());
        }
        self.leave_example();
        self.channels.clear();
        self.filename = device;
        self.select_bus("usb0".into());
        self.engine.online = true;
        self.engine.device = self.filename.clone();
        self.engine.armed = false;
        self.engine.message.clear();
        self.usb = Usb {
            available: true,
            bitrate: self.usb.bitrate,
            ..Default::default()
        };
        self.activate(Tab::Receive);
        Ok(())
    }
    pub fn usb_closed(&mut self) {
        self.usb.connecting = false;
        self.engine.commands.get_mut().clear();
        self.engine.armed = false;
        self.engine.generation += 1;
        self.engine.online = false;
    }
    pub fn usb_frame(
        &mut self,
        raw: u32,
        dlc: u8,
        bytes: &[u8],
        tx: bool,
        ms: f64,
    ) -> Result<(), String> {
        if !self.engine.online || dlc > 15 || bytes.len() != usize::from(dlc.min(8)) {
            return Err("Invalid USB CAN frame or disconnected adapter.".into());
        }
        let id = raw & 0x1fff_ffff;
        let extended = raw & 0x8000_0000 != 0;
        let mut frame = if raw & 0x2000_0000 != 0 {
            CanFrame::error(id, bytes)?
        } else if raw & 0x4000_0000 != 0 {
            CanFrame::new_remote(id, dlc.min(8).into(), extended)?
        } else if extended {
            CanFrame::new_eff(id, bytes)?
        } else {
            CanFrame::new(id, bytes)?
        };
        if dlc > 8 && !frame.is_error() {
            frame = frame.with_raw_dlc(dlc)?;
        }
        frame.meta.source = Source::Host;
        frame.meta.event = if tx {
            self.usb.tx += 1;
            Event::Tx
        } else {
            self.usb.rx += 1;
            Event::Rx
        };
        frame.set_timestamp(Some((ms * 1000.) as u64));
        self.engine.receive(frame)?;
        if raw & 0x2000_0040 == 0x2000_0040 {
            return Err("CAN bus off. Check the wiring and bitrate before reconnecting.".into());
        }
        Ok(())
    }
    pub fn capture(&self) -> String {
        let mut out = String::new();
        for e in &self.engine.preview {
            let time = e.timestamp().unwrap_or_default();
            let _ = write!(out, "({}.{:06}) usb0 ", time / 1_000_000, time % 1_000_000);
            if e.is_error() {
                let _ = write!(out, "{:08X}#", e.id() | 0x2000_0000);
            } else if e.is_extended() {
                let _ = write!(out, "{:08X}#", e.id());
            } else {
                let _ = write!(out, "{:03X}#", e.id());
            }
            if e.is_rtr() {
                let _ = write!(out, "R{}", e.dlc().min(8));
            } else {
                for b in e.data() {
                    let _ = write!(out, "{b:02X}");
                }
            }
            if e.dlc() > 8 {
                let _ = write!(out, "_{:X}", e.dlc());
            }
            let _ = writeln!(out, " {}", e.meta.event.direction());
        }
        out
    }
}

impl Workspace {
    pub(super) fn can_open_example(&self) -> bool {
        !self.engine.online && !self.usb.connecting
    }

    pub(super) fn connection_status(&mut self, ui: &mut Ui) {
        let (dot, _) = ui.allocate_exact_size(vec2(9., 9.), egui::Sense::hover());
        if self.engine.online {
            ui.painter().circle_filled(dot.center(), 4., ACCENT);
            ui.add_sized(
                [195., 23.],
                egui::Label::new(RichText::new(&self.filename).strong()).truncate(),
            )
            .on_hover_text(&self.filename);
            ui.weak(format!("{} kbit/s", RATES[self.usb.bitrate]));
            if ui.available_width() > 235. {
                ui.weak(format!("RX {}   TX {}", self.usb.rx, self.usb.tx));
            }
            if ui.button("Disconnect").clicked() {
                self.action = "disconnect".into();
            }
            return;
        }
        ui.painter().circle_stroke(
            dot.center(),
            3.5,
            Stroke::new(1.3_f32, ui.visuals().weak_text_color()),
        );
        if self.project.example.is_some() {
            ui.colored_label(ACCENT, "Demonstration · Offline");
        } else if self.channels.len() > 1 {
            let mut channel = self.engine.bus.clone();
            egui::ComboBox::from_id_salt("channel")
                .selected_text(&channel)
                .show_ui(ui, |ui| {
                    for name in self.channels.keys() {
                        ui.selectable_value(&mut channel, name.clone(), name);
                    }
                });
            if self.engine.bus != channel {
                self.select_bus(channel);
            }
        } else if !self.channels.is_empty() {
            ui.add(egui::Label::new(&self.filename).truncate());
        } else {
            ui.weak("Disconnected");
        }
    }

    fn driver_note(ui: &mut Ui) {
        ui.weak(
            "The web app supports only the gs_usb driver. For more drivers, use the desktop app.",
        );
    }
    pub(super) fn usb_setup(&mut self, ui: &mut Ui) {
        if self.usb.available {
            ui.label("Connect an SH-C31A or compatible adapter directly in this tab.");
        } else {
            ui.label("Use Chrome or Edge with WebUSB for direct CAN access. You can open files in this browser.");
        }
        Self::driver_note(ui);
        ui.add_space(3.);
        ui.horizontal(|ui| {
            let label = if self.usb.connecting { "Connecting…" } else { "Connect USB…" };
            let button = Button::new(RichText::new(label).strong().color(Color32::from_rgb(14, 36, 38))).fill(ACCENT);
            let demo_active = self.demonstration_active();
            if ui.add_enabled(self.usb.available && !self.usb.connecting && !demo_active, button)
                .on_disabled_hover_text(if demo_active {
                    "Stop demonstration before connecting USB."
                } else if self.usb.connecting {
                    "Waiting for the USB adapter."
                } else {
                    "WebUSB is unavailable in this browser."
                })
                .on_hover_text("Use channel 0 on an authorised Classical CAN bus. The adapter can acknowledge frames even with TX disarmed.")
                .clicked()
            {
                self.usb.connecting = true;
                self.action = format!("connect:{}", RATES[self.usb.bitrate] * 1000);
            }
            ui.add_enabled_ui(!self.usb.connecting, |ui| {
                egui::ComboBox::from_id_salt("bitrate")
                    .selected_text(format!("{} kbit/s", RATES[self.usb.bitrate]))
                    .show_ui(ui, |ui| {
                        for (index, rate) in RATES.iter().enumerate() {
                            ui.selectable_value(&mut self.usb.bitrate, index, format!("{rate} kbit/s"));
                        }
                    });
            });
            ui.hyperlink_to("USB setup and other drivers", "https://cyborg-dynamics-engineering.github.io/cyder-vis/cli.html#connect-to-a-live-bus");
            if self.can_export() && ui.button("Save CAN log").clicked() {
                self.action = "capture".into();
            }
        });
    }
    pub(super) fn can_export(&self) -> bool {
        self.engine.can_export()
    }
    pub(super) fn interfaces(&mut self, ui: &mut Ui) {
        if !self.engine.online {
            if self.project.split.is_none() {
                self.start_page(ui);
            } else {
                ui.heading("CAN interfaces");
                self.demonstration_notice(ui);
                self.usb_setup(ui);
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.strong("CAN interfaces");
            ui.weak("1 running");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(self.can_export(), Button::new("Save CAN log"))
                    .clicked()
                {
                    self.action = "capture".into();
                }
            });
        });
        ui.add_space(4.);
        Self::driver_note(ui);
        egui::Grid::new("can-interfaces")
            .striped(true)
            .min_row_height(30.)
            .spacing([16., 4.])
            .show(ui, |ui| {
                for (name, width) in [
                    ("Interface", (ui.available_width() - 502.).max(145.)),
                    ("Bitrate", 155.),
                    ("RX frames", 80.),
                    ("TX frames", 80.),
                    ("Action", 90.),
                ] {
                    ui.add_sized(
                        [width, 25.],
                        egui::Label::new(RichText::new(name).strong()).halign(egui::Align::Min),
                    );
                }
                ui.end_row();
                ui.strong(&self.filename);
                ui.label(format!("Classic · {} kbit/s", RATES[self.usb.bitrate]));
                ui.label(self.usb.rx.to_string());
                ui.label(self.usb.tx.to_string());
                if ui.button("Disconnect").clicked() {
                    self.action = "disconnect".into();
                }
                ui.end_row();
            });
    }
}
