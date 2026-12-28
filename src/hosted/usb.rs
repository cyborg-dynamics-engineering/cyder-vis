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
    armed: bool,
    cyclic: bool,
    extended: bool,
    id: String,
    data: String,
    cycle: u32,
    rx: usize,
    tx: usize,
}

const RATES: [u32; 9] = [500, 1000, 800, 250, 125, 100, 50, 20, 10];

#[wasm_bindgen]
impl Workspace {
    pub fn usb_available(&mut self, available: bool) {
        self.usb.available = available;
    }
    pub fn usb_connected(&mut self, device: String) {
        if self.simulated {
            self.engine = Engine::default();
            self.live = Live::default();
            self.database.clear();
        }
        self.simulated = false;
        self.channels.clear();
        self.filename = device;
        self.select_bus("usb0".into());
        self.engine.online = true;
        self.engine.message.clear();
        self.usb = Usb {
            available: true,
            bitrate: self.usb.bitrate,
            ..Default::default()
        };
        self.tab = Tab::Receive;
    }
    pub fn usb_closed(&mut self) {
        self.usb.connecting = false;
        self.usb.armed = false;
        self.usb.cyclic = false;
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
    pub(super) fn usb_status(&mut self, ui: &mut Ui) {
        if self.engine.online {
            if self.usb.armed {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    if self.usb.cyclic {
                        "Cyclic TX"
                    } else {
                        "TX enabled"
                    },
                );
                if ui.button("Stop All TX").clicked() {
                    self.usb.armed = false;
                    self.usb.cyclic = false;
                    self.action = "stop".into();
                }
            } else {
                ui.colored_label(ACCENT, "USB · RX only");
            }
            ui.weak(format!("RX {}   TX {}", self.usb.rx, self.usb.tx));
        } else if self.usb.connecting {
            ui.weak("Connecting…");
        } else if self.simulated {
            ui.weak("Simulated · Offline");
        } else if self.engine.bus == "usb0" && self.channels.is_empty() {
            ui.weak("USB · Disconnected");
        } else {
            ui.weak("Local file · Offline");
        }
    }

    pub(super) fn interfaces(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui, |ui| {
            ui.set_max_width(760.);
            ui.add_space(12.);
            let transmit = self.tab == Tab::Transmit;
            ui.heading(if transmit { "Transmit on USB CAN" } else { "Live CAN" });
            ui.add_space(6.);
            if self.engine.online {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&self.filename);
                    ui.label(format!("Channel 0  ·  {} kbit/s  ·  Classical CAN", RATES[self.usb.bitrate]));
                    if ui.button("Disconnect").clicked() {
                        self.action = "disconnect".into();
                    }
                });
                ui.add_space(10.);
                if transmit {
                    self.transmit(ui);
                } else {
                    ui.label("Use Receive for the latest values or Trace for individual frames. Open a DBC to decode live signals.");
                    ui.horizontal(|ui| {
                        if ui.button("Open DBC…").clicked() { self.action = "dbc".into(); }
                        if ui.button("Receive").clicked() { self.tab = Tab::Receive; }
                        if ui.button("Transmit").clicked() { self.tab = Tab::Transmit; }
                    });
                }
            } else {
                ui.label("Connect an SH-C31A or compatible gs_usb adapter directly from this tab. No desktop app is needed. Select the bus bitrate before connecting.");
                ui.add_space(8.);
                if self.usb.available {
                    ui.add_enabled_ui(!self.usb.connecting, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Bitrate");
                            egui::ComboBox::from_id_salt("bitrate")
                                .selected_text(format!("{} kbit/s",RATES[self.usb.bitrate]))
                                .show_ui(ui, |ui| {
                                    for (index, rate) in RATES.iter().enumerate() {
                                        ui.selectable_value(&mut self.usb.bitrate,index,format!("{rate} kbit/s"));
                                    }
                                });
                            if ui.button("Connect USB…").clicked() {
                                self.usb.connecting = true;
                                self.action = format!("connect:{}",RATES[self.usb.bitrate]*1000);
                            }
                        });
                    });
                } else {
                    ui.colored_label(ui.visuals().warn_fg_color, "WebUSB is unavailable here. Open this page in Chrome or Edge on a computer with USB access.");
                }
                ui.add_space(6.);
                ui.weak("Classical CAN · Channel 0 · Starts with TX disabled. The controller can acknowledge frames. Only connect to an authorised bus.");
                ui.label("If access fails, check USB permissions. Linux SocketCAN and other drivers can hold the interface. Windows needs WinUSB.");
                ui.hyperlink_to("USB setup and troubleshooting", "https://cyborg-dynamics-engineering.github.io/cyder-vis/cli.html#connect-to-a-live-bus");
            }
            if self.engine.bus == "usb0" && self.channels.is_empty() && !self.engine.preview.is_empty() {
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    if ui.button("Save CAN log").clicked() { self.action = "capture".into(); }
                    ui.weak("Most recent 100,000 frames · Browser timestamps");
                });
            }
            if !self.engine.online {
                ui.add_space(16.);
                ui.separator();
                ui.collapsing("Other adapters and native drivers", |ui| self.instructions(ui));
                ui.add_space(12.);
                ui.heading("Inspect a recording");
                ui.label("Drop a candump log and an optional DBC file here. Files stay in this tab.");
                ui.horizontal(|ui| {
                    if ui.button("Open files…").clicked() { self.action = "open".into(); }
                    if ui.button("Reset to motion example").clicked() && let Err(e) = self.example() { self.engine.error(e); }
                    ui.hyperlink_to("Source", "https://github.com/cyborg-dynamics-engineering/cyder-vis");
                    ui.hyperlink_to("Licences","https://app.cydervis.com/licences.txt");
                });
            }
        });
    }

    fn transmit(&mut self, ui: &mut Ui) {
        let usb = &mut self.usb;
        ui.label("Check the target and payload. A cycle of 0 sends once. Repeats continue in hidden tabs, but browser timers can slow down or pause.");
        ui.add_space(12.);
        ui.add_enabled_ui(!usb.cyclic, |ui| {
            ui.horizontal(|ui| {
                ui.label("CAN ID (hex)");
                ui.add(
                    egui::TextEdit::singleline(&mut usb.id)
                        .desired_width(90.)
                        .char_limit(8),
                );
                ui.checkbox(&mut usb.extended, "EXT");
                ui.label("Data (hex)");
                ui.add(
                    egui::TextEdit::singleline(&mut usb.data)
                        .desired_width(205.)
                        .char_limit(32),
                );
                ui.label("Cycle (ms)");
                ui.add(egui::DragValue::new(&mut usb.cycle).range(0..=9999));
            });
        });
        ui.add_space(10.);
        if !usb.armed {
            if ui
                .button(format!("Enable TX on {}", self.filename))
                .clicked()
            {
                self.action = "arm".into();
                usb.armed = true;
            }
        } else if !usb.cyclic
            && ui
                .button(if usb.cycle == 0 {
                    "Send once"
                } else {
                    "Start cyclic TX"
                })
                .clicked()
        {
            let id = u32::from_str_radix(usb.id.trim(), 16);
            let text: String = usb.data.split_ascii_whitespace().collect();
            if let Ok(id) = id
                && usb.id.trim().bytes().all(|b| b.is_ascii_hexdigit())
                && id <= if usb.extended { 0x1fff_ffff } else { 0x7ff }
                && text.len() <= 16
                && text.len().is_multiple_of(2)
                && text.bytes().all(|b| b.is_ascii_hexdigit())
            {
                let data: Vec<_> = (0..text.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
                    .collect();
                self.action = serde_json::json!({"id":id,"extended":usb.extended,"data":data,"cycle":usb.cycle}).to_string();
                usb.cyclic = usb.cycle > 0;
                self.engine.message.clear();
            } else {
                self.engine
                    .error("Enter a valid hexadecimal ID and up to eight complete data bytes.");
            }
        }
        if usb.armed {
            ui.colored_label(ui.visuals().warn_fg_color,"Use Stop All TX in the toolbar to disarm. A frame already submitted may still finish.");
        }
    }
}
