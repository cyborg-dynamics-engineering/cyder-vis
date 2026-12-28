//! Static build of the CyderVis dashboard. No native CAN driver, HTTP service,
//! updater, system calls or connection tokens are linked into this target.
#![cfg(target_arch = "wasm32")]
#![allow(dead_code)] // Only selected parts of the shared modules are used.
mod can_parser;
mod candump_line;
#[path = "hosted/classic.rs"]
mod classic;
mod command;
mod databases;
mod dbc_filter;
mod dbc_tool;
mod dbc_transmit;
#[path = "app/decoding.rs"]
mod decoding;
#[path = "hosted/engine.rs"]
mod engine;
mod fd;
#[path = "app/filters.rs"]
mod filters;
mod frame;
mod frame_text;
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
#[path = "hosted/panels.rs"]
mod panels;
mod popup;
mod probe;
mod provenance;
#[path = "decoded.rs"]
mod recording;
mod sample;
#[path = "app/start.rs"]
mod start;
mod style;
mod tabs;
mod timestamps;
mod timing;
#[path = "app/titlebar.rs"]
mod titlebar;
#[path = "app/trace.rs"]
mod trace;
mod trace_filter;
mod transmit;
#[path = "hosted/usb.rs"]
mod usb;
#[path = "app/workspace.rs"]
mod workspace;

use can_parser::CanParser;
use egui::{Button, Frame, Stroke, TextEdit, vec2};
use egui::{Color32, Context, RichText, ScrollArea, Ui};
use engine::Engine;
use frame_text::format_can_frame;
use panels::{Project, Trace};
use std::path::PathBuf;
type App = Workspace;
use frame::CanFrame;
use live::{Layout, Live};
use std::collections::BTreeMap;
use style::{ACCENT, BAR};
use tabs::Tab;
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
    usb: usb::Usb,
    channels: BTreeMap<String, Vec<CanFrame>>,
    filename: String,
    database: String,
    action: String,
    icon: egui::TextureHandle,
    dragging_tab: Option<Tab>,
    project: Project,
    tx: transmit::Transmit,
    trace: Trace,
    editor: dbc_tool::Editor,
    probe: probe::Probe,
    about: bool,
    filter_open: bool,
    library_open: bool,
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
        let workspace = Self {
            icon: ctx.load_texture(
                "CyderVis",
                egui::ColorImage::new([1, 1], vec![ACCENT]),
                Default::default(),
            ),
            ctx,
            painter: Default::default(),
            engine: Engine::new(),
            live: Default::default(),
            tab: Tab::Interface,
            usb: Default::default(),
            channels: Default::default(),
            filename: String::new(),
            database: String::new(),
            action: String::new(),
            dragging_tab: None,
            project: Default::default(),
            tx: Default::default(),
            trace: Trace {
                table: trace::Table::new(),
                ..Default::default()
            },
            editor: Default::default(),
            probe: Default::default(),
            about: false,
            filter_open: false,
            library_open: false,
        };

        Ok(workspace)
    }

    pub fn set_icon(&mut self, bytes: &[u8]) {
        if bytes.len() == 128 * 128 * 4 {
            self.icon.set(
                egui::ColorImage::from_rgba_unmultiplied([128, 128], bytes),
                Default::default(),
            );
        }
    }
    pub fn edit_dbc(&mut self, name: String, data: &[u8]) -> Result<(), String> {
        if data.len() > 16 * 1024 * 1024 {
            return Err("DBC exceeds 16 MiB.".into());
        }
        self.editor.import(&name, data)
    }
    pub fn dbc_source(&self) -> String {
        self.editor.download()
    }
    pub fn demo(&mut self) -> Result<(), String> {
        self.example(true)
    }
    pub fn draw(&mut self, json: &str, time: f64) -> Result<Vec<u8>, String> {
        let input: input::Frame = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let fresh = input.fresh;
        if let Some(demo) = &mut self.project.example {
            demo.advance(time, &mut self.engine)?;
        }
        self.engine.plot(&mut self.live);
        self.tx.tick(&mut self.engine);
        let ctx = self.ctx.clone();
        let output = ctx.run(input.into_raw(time), |ctx| self.ui(ctx));
        Ok(self.painter.encode(&ctx, output, fresh))
    }
    pub fn take_action(&mut self) -> String {
        if let Some(command) = self.engine.commands.get_mut().pop_front() {
            return command;
        }
        if let Some(command) = self.editor.take_action() {
            return command.into();
        }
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
                self.tx.stop_all(&mut self.engine);
                self.engine.dbc_generation += 1;
                self.engine.parser = dbc;
                self.project.watches.clear();
                self.live = Live::default();
                self.engine.plotted.clear();
                if self.project.bundled {
                    self.channels.clear();
                    self.filename.clear();
                    self.project.example = None;
                    self.project.bundled = false;
                }
                if self.engine.online || (self.engine.bus == "usb0" && self.channels.is_empty()) {
                    self.engine.redecode();
                } else {
                    self.select_bus(if self.channels.is_empty() {
                        String::new()
                    } else {
                        self.engine.bus.clone()
                    });
                }
            }
            self.database = name;
            self.activate(Tab::Dbc);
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
            self.project.name = name;
            let tab: Tab = serde_json::from_value(project["tab"].clone()).unwrap_or(Tab::Dashboard);
            self.project.split = project
                .get("split")
                .and_then(|v| serde_json::from_value(v.clone()).ok());
            if workspace::validate(tab, self.project.split.as_ref()).is_err() {
                self.project.split = None;
            }
            self.project.panel = project["panel"].as_f64().unwrap_or(0.).clamp(0., 8192.) as f32;
            self.tab = tab;
            if self.engine.parser.dbc().is_some() {
                self.project.watches =
                    serde_json::from_value(project["watches"].take()).unwrap_or_default();
                self.project
                    .watches
                    .retain(|name, _| !name.trim().is_empty() && name.len() <= 128);
                if self.project.watches.len() > 256 {
                    self.project.watches.clear();
                }
                if let Ok(selection) = serde_json::from_value(project["selection"].take()) {
                    self.engine.select_messages(selection)?;
                }
            }
        } else {
            if self.engine.online {
                return Err("Disconnect USB before opening a recorded log.".into());
            }
            let channels = log(data)?;
            let bus = channels.keys().next().unwrap().clone();
            self.leave_example();
            self.channels = channels;
            self.filename = name;
            self.select_bus(bus);
            self.activate(Tab::Receive);
        }
        self.engine.message.clear();
        Ok(())
    }

    // Save a new, disarmed desktop project. Never inherit a referenced
    // project's paths, interface configuration or transmit templates.
    pub fn project(&self) -> String {
        let mut project: serde_json::Value = serde_json::from_str(EXAMPLE).unwrap();
        project["tab"] = serde_json::json!(self.tab);
        project["watches"] = serde_json::json!(&self.project.watches);
        project["selection"] = serde_json::json!(self.engine.selection());
        project["split"] = serde_json::json!(&self.project.split);
        project["panel"] = serde_json::json!(self.project.panel.round().max(170.) as u32);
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
        if self.visible(Tab::Interface) && self.demonstration_active() {
            return format!("Interface · {} · USB disabled", self.demonstration_status());
        }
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
    fn stop_demonstration(&mut self) {
        self.project.example = None;
        self.filename.clear();
        self.select_bus(String::new());
        self.live.reset_samples();
    }

    fn leave_example(&mut self) {
        if self.project.bundled {
            self.engine = Engine::default();
            self.tx = Default::default();
            self.project = Default::default();
            self.live = Live::default();
            self.database.clear();
        }
    }

    fn example(&mut self, running: bool) -> Result<(), String> {
        if !self.can_open_example() {
            return Err(
                "Disconnect USB or cancel the connection before opening the example.".into(),
            );
        }
        self.channels.clear();
        self.project = Default::default();
        self.tx = Default::default();
        self.trace = Default::default();
        self.engine = Engine::default();
        self.engine.dbc_generation = 1;
        let (name, dbc, project) = if running {
            (
                "vehicle",
                include_bytes!("../examples/vehicle.dbc").as_slice(),
                include_bytes!("../examples/vehicle.cydervis").as_slice(),
            )
        } else {
            (
                "imu",
                include_bytes!("../examples/imu.dbc").as_slice(),
                EXAMPLE.as_bytes(),
            )
        };
        self.engine.parser = parser(dbc)?;
        self.database = format!("{name}.dbc");
        self.filename = format!("{name} dashboard");
        self.select_bus("example".into());
        self.open(format!("{name}.cydervis"), project)?;
        self.engine.timing = Default::default();
        self.project.bundled = true;
        self.project.example = Some(motion::Demo::start(&mut self.engine, running)?);
        Ok(())
    }
    fn select_bus(&mut self, bus: String) {
        self.engine
            .load(&bus, self.channels.get(&bus).map_or(&[], Vec::as_slice));
        self.trace.table = trace::Table::new();
        self.trace.applied.clear();
        self.trace.filter.clear();
    }
    fn ui(&mut self, ctx: &Context) {
        if self.demonstration_active() && !self.engine.display_paused {
            ctx.request_repaint_after(motion::REPAINT);
        }
        self.panels(ctx);
        self.tx.windows(ctx);
        self.trace.filter_window(ctx, &mut self.engine);
        if let Some(input) = self.trace.table.probe.take() {
            self.probe.open(ctx, input);
        }
        self.probe.show(
            ctx,
            &self.engine.history,
            self.engine.generation,
            &self.editor,
        );
        self.editor.show(ctx, false);
        self.dialogs(ctx);
    }
}
