//! Static build of the CyderVis dashboard. No CAN driver, HTTP service,
//! updater, system calls or connection tokens are linked into this target.
#![cfg(target_arch = "wasm32")]
#![allow(dead_code)] // Only the offline parts of the shared modules are used.
mod can_parser;
mod candump_line;
#[path = "hosted/classic.rs"]
mod classic;
mod databases;
#[path = "hosted/engine.rs"]
mod engine;
mod fd;
mod frame;
mod frequency;
mod health;
mod history;
#[path = "web/input.rs"]
mod input;
mod lanes;
mod live;
mod motion;
#[path = "web/paint.rs"]
mod paint;
mod provenance;
#[path = "decoded.rs"]
mod recording;
mod sample;
mod style;
mod tabs;
mod timestamps;
mod timing;
mod trace_filter;

use can_parser::CanParser;
use egui::{Color32, Context, RichText, ScrollArea, Ui};
use engine::{Engine, Id};
use frame::CanFrame;
use live::{Layout, Live};
use std::collections::BTreeMap;
use style::{ACCENT, BAR};
use tabs::{TABS, Tab};
use wasm_bindgen::prelude::*;

const EXAMPLE: &str = include_str!("../examples/imu-dashboard.cydervis");
const DOWNLOADS: &str = "https://www.cyborgautonomy.com/cyder-vis/#download";

#[wasm_bindgen]
pub struct Workspace {
    ctx: Context,
    painter: paint::Painter,
    engine: Engine,
    live: Live,
    tab: Tab,
    channels: BTreeMap<String, Vec<CanFrame>>,
    filename: String,
    database: String,
    simulated: bool,
    action: String,
    highlight: Option<u64>,
    search: String,
}

fn parser(bytes: &[u8]) -> Result<CanParser, String> {
    let text = can_parser::decode_dbc(bytes);
    let dbc = can_dbc::Dbc::try_from(text.as_str()).map_err(|e| format!("Cannot read DBC. {e}"))?;
    CanParser::from_database(dbc, can_parser::dbc_digest(&text)).map_err(|e| e.to_string())
}

fn log(bytes: &[u8]) -> Result<BTreeMap<String, Vec<CanFrame>>, String> {
    let mut channels = BTreeMap::<String, Vec<CanFrame>>::new();
    let mut first = None;
    let mut count = 0;
    for (idx, line) in bytes.split(|&b| b == b'\n').enumerate() {
        if line.trim_ascii().is_empty() {
            continue;
        }
        count += 1;
        if line.len() > 2048 || count > history::MAX_LIMIT {
            return Err(
                "Use the local app for logs over 100,000 frames or lines over 2,048 bytes.".into(),
            );
        }
        let (stamp, bus, mut frame) =
            candump_line::parse(line).map_err(|e| format!("Line {} · {e}", idx + 1))?;
        let time = candump_line::nanos(stamp).unwrap();
        let start = *first.get_or_insert(time);
        frame.set_timestamp(Some(((time - start).max(0) / 1000) as u64));
        channels.entry(bus.into()).or_default().push(frame);
        if channels.len() > 64 {
            return Err("Use the local app for more than 64 interfaces.".into());
        }
    }
    if channels.is_empty() {
        return Err("No candump frames in this file.".into());
    }
    for frames in channels.values_mut() {
        frames.sort_by_key(|f| f.timestamp());
    }
    Ok(channels)
}

#[wasm_bindgen]
impl Workspace {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Self, String> {
        let ctx = Context::default();
        ctx.set_embed_viewports(true);
        style::theme(&ctx);
        let mut workspace = Self {
            ctx,
            painter: Default::default(),
            engine: Default::default(),
            live: Default::default(),
            tab: Tab::Dashboard,
            channels: Default::default(),
            filename: String::new(),
            database: String::new(),
            simulated: false,
            action: String::new(),
            highlight: None,
            search: String::new(),
        };
        workspace.example()?;
        Ok(workspace)
    }

    pub fn draw(&mut self, json: &str, time: f64) -> Result<Vec<u8>, String> {
        let input: input::Frame = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let fresh = input.fresh;
        self.engine.plot(&mut self.live);
        let ctx = self.ctx.clone();
        let output = ctx.run(input.into_raw(time), |ctx| self.ui(ctx));
        Ok(self.painter.encode(&ctx, output, fresh))
    }
    pub fn take_action(&mut self) -> String {
        std::mem::take(&mut self.action)
    }
    pub fn error(&mut self, message: String) {
        self.engine.error(message);
    }
    pub fn open(&mut self, name: String, data: &[u8]) -> Result<(), String> {
        if data.len() > 16 * 1024 * 1024 {
            return Err("Open files over 16 MiB in the local app.".into());
        }
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".dbc") {
            let dbc = parser(data)?;
            if self.engine.parser.digest != dbc.digest {
                self.engine.parser = dbc;
                self.live = Live::default();
                self.engine.plotted.clear();
                if self.simulated {
                    self.channels.clear();
                    self.filename.clear();
                    self.simulated = false;
                }
                self.select_bus(if self.channels.is_empty() {
                    String::new()
                } else {
                    self.engine.bus.clone()
                });
            }
            self.database = name;
            self.tab = Tab::Dbc;
        } else if lower.ends_with(".cydervis") {
            let mut project: serde_json::Value =
                serde_json::from_slice(data).map_err(|e| e.to_string())?;
            if project["version"] != 1
                || project["additional"]
                    .as_array()
                    .is_some_and(|a| !a.is_empty())
            {
                return Err("Use the local app for multi-DBC or newer projects.".into());
            }
            if !project["dbc"].is_null() && project["dbc"]["sha256"] != self.engine.parser.digest {
                return Err("Open the matching DBC before importing this dashboard.".into());
            }
            let layout: Layout =
                serde_json::from_value(project["layout"].take()).map_err(|e| e.to_string())?;
            self.live = Live::restore(&mut self.engine, layout, false)?;
            self.engine.refresh = true;
            self.tab = Tab::Dashboard;
        } else {
            let channels = log(data)?;
            let bus = channels.keys().next().unwrap().clone();
            if self.simulated {
                self.engine = Engine::default();
                self.live = Live::default();
                self.database.clear();
            }
            self.simulated = false;
            self.channels = channels;
            self.filename = name;
            self.select_bus(bus);
            self.tab = Tab::Receive;
        }
        self.engine.message.clear();
        Ok(())
    }

    // Save a new, disarmed desktop project. Never inherit a referenced
    // project's paths, interface configuration or transmit templates.
    pub fn project(&self) -> String {
        let mut project: serde_json::Value = serde_json::from_str(EXAMPLE).unwrap();
        project["layout"] = serde_json::json!(self.live.layout());
        project["dbc"] = self
            .engine
            .parser
            .dbc()
            .map_or(serde_json::Value::Null, |dbc| {
                serde_json::json!({
                    "path":self.database,"version":dbc.version.0,"sha256":self.engine.parser.digest
                })
            });
        serde_json::to_string_pretty(&project).unwrap()
    }
    pub fn status(&self) -> String {
        format!(
            "{} · {} · {} frames · {} IDs",
            self.tab.name(),
            self.engine.bus,
            self.engine.preview.len(),
            self.engine.rows.len()
        )
    }
}

impl Workspace {
    fn example(&mut self) -> Result<(), String> {
        let mut frames = Vec::new();
        motion::frames(|f, _| frames.push(f))?;
        self.channels = BTreeMap::from([("example".into(), frames)]);
        self.simulated = true;
        self.engine = Engine {
            parser: parser(include_bytes!("../examples/imu.dbc"))?,
            ..Default::default()
        };
        self.database = "imu.dbc".into();
        self.filename = "Motion dashboard".into();
        self.select_bus("example".into());
        self.open("imu-dashboard.cydervis".into(), EXAMPLE.as_bytes())
    }
    fn select_bus(&mut self, bus: String) {
        self.engine
            .load(&bus, self.channels.get(&bus).map_or(&[], Vec::as_slice));
        self.highlight = None;
        self.search.clear();
    }
    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("CyderVis").size(18.).strong().color(ACCENT));
            ui.separator();
            if ui
                .button("Open files…")
                .on_hover_text("Open candump, DBC or a project layout")
                .clicked()
            {
                self.action = "open".into();
            }
            let save = ui.button("Save dashboard");
            if save
                .on_hover_text("Download a new project with this dashboard layout")
                .clicked()
            {
                self.action = "save".into();
            }
            if ui.button("Live CAN").clicked() {
                self.tab = Tab::Interface;
            }
            ui.separator();
            ui.weak(if self.simulated {
                "Simulated · Offline"
            } else {
                "Local file · Offline"
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let release = "https://github.com/cyborg-dynamics-engineering/cyder-vis/releases";
                ui.hyperlink_to(concat!("v", env!("CARGO_PKG_VERSION")), release);
                let manual = "https://cyborg-dynamics-engineering.github.io/cyder-vis/cli.html";
                ui.hyperlink_to("Manual", manual);
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let width = if ui.available_width() > 800. { 94. } else { 0. };
            for tab in TABS {
                let active = self.tab == tab;
                let label = RichText::new(tab.name()).strong();
                let label = if active { label.color(ACCENT) } else { label };
                let fill = if active {
                    ui.visuals().panel_fill
                } else {
                    Color32::from_rgb(39, 50, 64)
                };
                let button = egui::Button::new(label)
                    .fill(fill)
                    .min_size(egui::vec2(width, 32.));
                if ui.add(button).clicked() {
                    self.tab = tab;
                }
            }
        });
        if !self.engine.message.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Dismiss").clicked() {
                    self.engine.message.clear();
                }
                ui.colored_label(ui.visuals().warn_fg_color, &self.engine.message);
            });
        }
    }
    fn ui(&mut self, ctx: &Context) {
        let bar = egui::Frame::new().fill(BAR).inner_margin(8);
        egui::TopBottomPanel::top("workspace")
            .frame(bar)
            .show(ctx, |ui| self.toolbar(ui));
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.channels.len() > 1 {
                    let mut bus = self.engine.bus.clone();
                    egui::ComboBox::from_id_salt("bus")
                        .selected_text(&bus)
                        .show_ui(ui, |ui| {
                            for name in self.channels.keys() {
                                ui.selectable_value(&mut bus, name.clone(), name);
                            }
                        });
                    if bus != self.engine.bus {
                        self.select_bus(bus);
                    }
                }
                ui.weak(self.status());
                ui.separator();
                ui.add(
                    egui::Label::new(format!("{}   {}", self.filename, self.database)).truncate(),
                );
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Dashboard => self.live.dashboard(ui, &mut self.engine),
            Tab::Receive => self.live.table(ui, &mut self.engine),
            Tab::Timing => self.live.timing(ui, &mut self.engine),
            Tab::Interface | Tab::Transmit => self.interfaces(ui),
            Tab::Dbc => self.dbc(ui),
            Tab::Trace => self.trace(ui),
        });
        if let Some(number) = self.live.locate.take() {
            self.tab = Tab::Trace;
            self.highlight = Some(number);
            self.search.clear();
            ctx.request_repaint();
        }
    }
}

impl Workspace {
    fn interfaces(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui, |ui| self.instructions(ui));
    }
    fn instructions(&mut self, ui: &mut Ui) {
        ui.set_max_width(760.);
        ui.add_space(14.);
        ui.heading(if self.tab == Tab::Transmit {
            "Transmit on a local CAN bus"
        } else {
            "Connect to live CAN"
        });
        ui.label("Your adapter and its drivers stay on this computer. Start the local web app to open a private browser tab with the full desktop controls.");
        ui.add_space(10.);
        ui.hyperlink_to("1. Get CyderVis for Windows, macOS or Linux", DOWNLOADS);
        ui.label("2. Run the command for your installation in a terminal. Leave it running.");
        for (os, cmd) in [
            ("Linux", "cydervis web --open"),
            (
                "PowerShell",
                r#"& "$env:LOCALAPPDATA\Programs\CyderVis\cydervis.exe" web --open"#,
            ),
            (
                "macOS",
                "/Applications/CyderVis.app/Contents/MacOS/cydervis web --open",
            ),
        ] {
            ui.horizontal(|ui| {
                if ui.button("Copy").on_hover_text(os).clicked() {
                    ui.ctx().copy_text(cmd.to_owned());
                }
                ui.strong(os);
                ui.monospace(cmd);
            });
        }
        ui.label("3. In the private tab, choose Interface → Connect. To send, check the bus name in Transmit and choose Enable TX.");
        ui.colored_label(
            ui.visuals().warn_fg_color,
            "Cyclic sends continue in hidden tabs. Use Stop All TX to disarm.",
        );
        ui.add_space(16.);
        ui.separator();
        ui.heading("Inspect a recording here");
        ui.label("Drop a candump log and an optional DBC file onto this window. Files stay in this tab. Use Receive to add signals to a dashboard. You can also load a dashboard from a .cydervis project.");
        ui.horizontal(|ui| {
            if ui.button("Open files…").clicked() {
                self.action = "open".into();
            }
            if ui.button("Reset to motion example").clicked()
                && let Err(e) = self.example()
            {
                self.engine.error(e);
            }
            ui.hyperlink_to(
                "Source",
                "https://github.com/cyborg-dynamics-engineering/cyder-vis",
            );
            ui.hyperlink_to(
                "Licences",
                "https://cyborg-dynamics-engineering.github.io/cyder-vis/app/licences.txt",
            );
        });
    }
    fn dbc(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("Open DBC…").clicked() {
                self.action = "dbc".into();
            }
            ui.strong(&self.database);
        });
        ui.weak("Select a signal name in Receive to chart its recorded values.");
        if let Some(dbc) = self.engine.parser.dbc() {
            ScrollArea::vertical().show(ui, |ui| {
                for m in &dbc.messages {
                    ui.collapsing(
                        format!(
                            "{}    {}    ·    {} bytes",
                            databases::label(m.id.raw()),
                            m.name,
                            m.size
                        ),
                        |ui| {
                            for s in &m.signals {
                                ui.horizontal(|ui| {
                                    ui.colored_label(ACCENT, &s.name);
                                    ui.monospace(format!(
                                        "start {}    {} bits    × {} + {}    {}",
                                        s.start_bit, s.size, s.factor, s.offset, s.unit
                                    ));
                                });
                            }
                        },
                    );
                }
            });
        }
    }
    fn trace(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("CAN ID (hex)");
            ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(110.));
            if ui.button("Clear filter").clicked() {
                self.search.clear();
            }
            ui.weak("Click a frame to locate it on the dashboard.");
        });
        let query = self.search.trim().trim_start_matches("0x");
        let id = u32::from_str_radix(query, 16).ok();
        let rows = self
            .engine
            .preview
            .iter()
            .filter(|e| query.is_empty() || id == Some(e.id()))
            .collect::<Vec<_>>();
        ui.monospace(" Frame     Time (s)       CAN ID       Dir   Data (hex)");
        let mut scroll = ScrollArea::vertical();
        let height = ui.spacing().interact_size.y;
        let goto = self.highlight.take();
        if let Some(n) = goto {
            scroll = scroll.vertical_scroll_offset(
                (n.saturating_sub(1) as f32) * (height + ui.spacing().item_spacing.y),
            );
        }
        scroll.show_rows(ui, height, rows.len(), |ui, range| {
            for i in range {
                let e = rows[i];
                let bytes = e
                    .data()
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                let kind = if e.is_rtr() {
                    "RTR"
                } else if e.is_error() {
                    "ERR"
                } else if e.fd_flags.is_some() {
                    "FD"
                } else {
                    ""
                };
                let line = format!(
                    "{:6}    {:11.6}    {:10}   {:4}  {} {}",
                    e.number,
                    e.timestamp().unwrap_or_default() as f64 / 1e6,
                    Id::of(e).text(true),
                    e.meta.event.direction(),
                    bytes,
                    kind
                );
                if ui
                    .selectable_label(goto == Some(e.number), RichText::new(line).monospace())
                    .clicked()
                {
                    self.live.focus(e);
                    self.tab = Tab::Dashboard;
                }
            }
        });
    }
}
