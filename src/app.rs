mod about;
mod databases;
mod dual;
mod imu;
mod install;
mod project;
pub(crate) use project::{RecordingProfile, recording_profile};
mod titlebar;
mod trace;
mod triggers;

use crate::{
    dbc_filter::Selection,
    dbc_tool::Editor,
    engine::Engine,
    interfaces::Interfaces,
    live::Live,
    popup::{self, Confirm},
    recording::{
        session::{self, Scope},
        viewer::{MessagePicker, Viewer},
    },
    timestamps::Epoch,
    transmit::Transmit,
    updates::Updates,
};
use egui::{
    Button, Color32, Context, Frame, RichText, ScrollArea, Stroke, TextEdit, Ui, ViewportCommand,
    vec2,
};
use std::{path::PathBuf, time::Duration};

const ACCENT: Color32 = Color32::from_rgb(74, 211, 190);
const BAR: Color32 = Color32::from_rgb(27, 35, 46);

pub fn run() -> eframe::Result {
    // Mesa may wait indefinitely for a frame callback from a covered Wayland
    // surface. As in JacaPlan, child windows inherit this renderer setting.
    let wayland = cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some();
    let options = eframe::NativeOptions {
        viewport: titlebar::viewport(
            popup::viewport([1280., 800.], [760., 560.]).with_title("CyderVis"),
        ),
        vsync: !wayland,
        ..Default::default()
    };
    eframe::run_native(
        "CyderVis",
        options,
        Box::new(|cc| {
            #[cfg(windows)]
            titlebar::install(cc);
            let app = App {
                updates: Updates::local(),
                tools_prompt: crate::system_tools::InstallPrompt::detect(),
                ..App::new(&cc.egui_ctx)?
            };
            #[cfg(target_os = "linux")]
            let app = App {
                _clipboard: popup::clipboard::install(cc),
                ..app
            };
            Ok(Box::new(app))
        }),
    )
}

fn theme(ctx: &Context) {
    // Hack ships with egui and supplies arrows missing from the regular UI fonts.
    let mut fonts = egui::FontDefinitions::default();
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .push("Hack".into());
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = vec2(9., 6.);
        style.spacing.button_padding = vec2(10., 5.);
        style.spacing.interact_size.y = 25.;
        let v = &mut style.visuals;
        v.panel_fill = Color32::from_rgb(19, 25, 34);
        v.window_fill = BAR;
        v.faint_bg_color = Color32::from_white_alpha(6);
        v.extreme_bg_color = Color32::from_rgb(16, 22, 30);
        v.selection.bg_fill = Color32::from_rgb(28, 84, 85);
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.hyperlink_color = ACCENT;
        v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(206, 218, 230);
        v.widgets.noninteractive.bg_stroke.color = Color32::from_rgb(53, 65, 79);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(43, 56, 71);
        v.widgets.inactive.bg_fill = Color32::from_rgb(43, 56, 71);
        v.widgets.inactive.fg_stroke.color = Color32::from_rgb(220, 229, 239);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(53, 76, 91);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        v.warn_fg_color = Color32::from_rgb(247, 192, 103);
        v.error_fg_color = Color32::from_rgb(255, 131, 132);
    });
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Tab {
    Imu,
    Interface,
    Plot,
    Transmit,
    Dbc,
    Trace,
}

fn tab_bar(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        // Keep the baseline fixed on hover and while pressing a tab.
        ui.visuals_mut().widgets.hovered.expansion = 0.;
        ui.visuals_mut().widgets.active.expansion = 0.;
        contents(ui);
    });
    ui.painter().hline(
        ui.max_rect().x_range(),
        row.response.rect.bottom(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

fn tab_button(ui: &mut Ui, label: &str, selected: bool, width: f32) -> bool {
    let mut text = RichText::new(label).strong();
    if selected {
        text = text.color(ACCENT);
    }
    ui.add(
        Button::new(text)
            .selected(selected)
            .min_size(vec2(width, 28.))
            .corner_radius(egui::CornerRadius {
                nw: 5,
                ne: 5,
                sw: 0,
                se: 0,
            }),
    )
    .clicked()
}

struct App {
    other: Option<Box<dual::Other>>,
    joined: Option<PathBuf>,
    probe: crate::probe::Probe,
    imu_armed: Option<u64>,
    mapping: databases::Editor,
    project: project::State,
    engine: Engine,
    about: about::About,
    updates: Updates,
    interfaces: Interfaces,
    live: Live,
    tx: Transmit,
    trace: Trace,
    editor: Editor,
    viewer: Viewer,
    picker: Option<MessagePicker>,
    tab: Tab,
    error_dialog: Confirm,
    tools_prompt: Option<crate::system_tools::InstallPrompt>,
    tools_dialog: Confirm,
    confirm_exit: Option<Confirm>,
    #[cfg(target_os = "linux")]
    _clipboard: Option<popup::clipboard::Listener>,
    exiting: bool,
    icon: egui::TextureHandle,
}

impl App {
    fn new(ctx: &Context) -> std::io::Result<Self> {
        theme(ctx);
        let image = image::load_from_memory(include_bytes!("../assets/icon_flat.png"))
            .expect("embedded application icon")
            .into_rgba8();
        let icon = ctx.load_texture(
            "CyderVis",
            egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                &image,
            ),
            egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
        );
        Ok(Self {
            other: None,
            joined: None,
            engine: Engine::new()?,
            project: Default::default(),
            probe: Default::default(),
            imu_armed: None,
            mapping: Default::default(),
            about: about::About::default(),
            updates: Updates::default(),
            interfaces: Interfaces::default(),
            live: Live::default(),
            tx: Transmit::default(),
            trace: Trace::new(),
            editor: Editor::default(),
            viewer: Viewer::default(),
            picker: None,
            tab: Tab::Interface,
            error_dialog: Confirm::default(),
            tools_prompt: None,
            tools_dialog: Confirm::default(),
            confirm_exit: None,
            #[cfg(target_os = "linux")]
            _clipboard: None,
            exiting: false,
            icon,
        })
    }

    fn dbc_actions(&mut self, ui: &mut Ui) {
        let engine = &mut self.engine;
        let can_change = self.picker.is_none() && !engine.tx_stopping();
        let hint = "Finish filtering and wait for Stop All TX.";
        if ui
            .add_enabled(can_change, Button::new("Load DBC file…"))
            .on_disabled_hover_text(hint)
            .clicked()
        {
            let directory = engine
                .dbc_path
                .as_ref()
                .and_then(|p| p.parent())
                .map(PathBuf::from)
                .unwrap_or_else(home);
            if let Some(path) = rfd::FileDialog::new()
                .set_directory(directory)
                .add_filter("CAN database", &["dbc"])
                .pick_file()
            {
                if engine.connected().is_some() || engine.databases.files.len() > 1 {
                    self.mapping.edit(engine.single_map(Some(path)));
                    self.tab = Tab::Dbc;
                } else if let Err(e) = engine.load_dbc(Some(path)) {
                    engine.error(e);
                } else {
                    self.mapping = Default::default();
                }
            }
        }
        if ui
            .add_enabled(
                can_change && engine.dbc_path.is_some(),
                Button::new("Clear DBC"),
            )
            .on_disabled_hover_text(hint)
            .clicked()
        {
            if engine.connected().is_some() || engine.databases.files.len() > 1 {
                self.mapping.edit(engine.single_map(None));
                self.tab = Tab::Dbc;
            } else if let Err(e) = engine.load_dbc(None) {
                engine.error(e);
            } else {
                self.mapping = Default::default();
            }
        }
        if ui
            .add_enabled(engine.dbc_path.is_some(), Button::new("Filter…"))
            .clicked()
            && let Some(dbc) = engine.parser.dbc()
        {
            if let Some(picker) = &self.picker {
                picker.focus(ui.ctx());
            } else {
                let selection = engine.selection();
                self.picker = Some(MessagePicker::new(
                    dbc.messages.iter().map(|m| m.name.clone()),
                    selection.messages.as_ref(),
                    selection.non_decoded,
                ));
            }
        }
    }

    fn dbc(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .id_salt("dbc settings")
            .show(ui, |ui| {
                ui.heading("Live decoding");
                self.project_panel(ui);
                ui.horizontal_wrapped(|ui| self.dbc_actions(ui));
                self.database_panel(ui);
                let engine = &self.engine;
                if let (Some(path), Some(dbc)) = (&engine.dbc_path, engine.parser.dbc()) {
                    ui.label(path.display().to_string());
                    let selection = engine.selection();
                    let count = dbc.messages.len();
                    ui.weak(format!(
                        "{} of {count} message types selected  ·  Non-decoded frames {}",
                        selection.messages.as_ref().map_or(count, |s| s.len()),
                        if selection.non_decoded {
                            "included"
                        } else {
                            "hidden"
                        }
                    ));
                } else {
                    ui.weak(
                        "Load a DBC file to decode incoming frames and transmit named signals.",
                    );
                }
                ui.add_space(6.);
                ui.separator();
                ui.heading("Database editor");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Open DBC tool…").clicked() {
                        self.editor.open(ui.ctx());
                    }
                    ui.weak("Create, edit and validate DBC files offline.");
                });
            });
    }

    fn panels(&mut self, ctx: &Context) {
        self.header(ctx);
        self.pair_bar(ctx);
        let height = ctx.available_rect().height();
        let max = (height - 165.).max(170.);
        let min = self.project.resize.take().map(|v| v.clamp(170., max));
        let panel = egui::TopBottomPanel::bottom("tools")
            .resizable(true)
            .height_range(min.unwrap_or(170.)..=min.unwrap_or(max))
            .default_height((height * 0.43).max(240.))
            .frame(
                Frame::new()
                    .fill(BAR)
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(ctx, |ui| {
                ui.set_min_height(ui.available_height());
                tab_bar(ui, |ui| {
                    for (tab, title) in [
                        (Tab::Interface, "Interface"),
                        (Tab::Plot, "Plot"),
                        (Tab::Transmit, "Transmit"),
                        (Tab::Dbc, "DBC"),
                        (Tab::Trace, "Trace"),
                    ] {
                        if tab_button(ui, title, self.tab == tab, 94.) {
                            self.tab = tab;
                        }
                    }
                    if self.project.imu.is_some()
                        && tab_button(ui, "IMU", self.tab == Tab::Imu, 60.)
                    {
                        self.tab = Tab::Imu;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.tx.controls(ui, &mut self.engine);
                    });
                });
                ui.add_space(4.);
                match self.tab {
                    Tab::Imu => self.imu_panel(ui),
                    Tab::Interface => {
                        if self.other.is_none()
                            && ui
                                .add_enabled(
                                    self.picker.is_none() && !self.engine.tx_stopping(),
                                    Button::new("Enable two buses"),
                                )
                                .clicked()
                        {
                            self.enable_pair();
                        }
                        self.interfaces.ui(ui, &mut self.engine);
                    }
                    Tab::Plot => {
                        self.live.plot(ui, &mut self.engine);
                        if let Some(n) = self.live.locate.take() {
                            self.trace.table.select(n, true);
                            self.tab = Tab::Trace;
                        }
                    }
                    Tab::Transmit => self.tx.ui(ui, &mut self.engine),
                    Tab::Dbc => self.dbc(ui),
                    Tab::Trace => self.trace.ui(ui, &mut self.engine),
                }
            });
        self.project.panel = panel.response.rect.height();
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                if self.tab == Tab::Trace {
                    let before = self.trace.table.selected;
                    let following = self.trace.table.follow;
                    self.trace.table.ui(ui, &mut self.engine);
                    if !self.trace.table.follow
                        && (following || before != self.trace.table.selected)
                        && let Some(n) = self.trace.table.selected
                        && let Ok(i) = self.engine.history.binary_search_by_key(&n, |e| e.number)
                    {
                        self.live.focus(&self.engine.history[i]);
                    }
                } else {
                    self.live.table(ui, &mut self.engine);
                }
            });
    }

    fn restart_blocker(&self) -> Option<&'static str> {
        if self.joined.is_some()
            || self
                .other
                .as_ref()
                .is_some_and(|peer| peer.engine.connected().is_some())
            || self.engine.recording
            || self.engine.connected().is_some()
        {
            Some("Stop recording and disconnect from CAN before restarting.")
        } else if self.editor.is_dirty() || self.confirm_exit.is_some() {
            Some("Save or discard your DBC edits before restarting.")
        } else if self.viewer.busy() {
            Some("Finish the current MF4 operation before restarting.")
        } else if self.interfaces.managing_bus() {
            Some(
                "Finish interface setup and stop any interfaces started by CyderVis before restarting.",
            )
        } else {
            None
        }
    }

    fn dialogs(&mut self, ctx: &Context) {
        self.project_dialog(ctx);
        self.about.show(ctx);
        if self.updates.is_open()
            && let Some(exe) = self.updates.show(ctx, self.restart_blocker())
            && self.restart_blocker().is_none()
        {
            match std::process::Command::new(exe).spawn() {
                Ok(_) => ctx.send_viewport_cmd(ViewportCommand::Close),
                Err(_) => self.updates.restart_failed(ctx),
            }
        }
        self.interfaces.window(ctx, &mut self.engine);
        self.viewer.show(ctx);
        if let Some(input) = self.viewer.take_probe() {
            self.probe.open(ctx, input);
        }
        if let Some(input) = self.trace.table.probe.take() {
            self.probe.open(ctx, input);
        }
        self.probe.show(
            ctx,
            &self.engine.history,
            self.engine.generation,
            &self.editor,
        );
        self.tx.windows(ctx);
        if let Some(picker) = &mut self.picker
            && let Some(apply) = picker.show(ctx)
        {
            if apply {
                let selection = Selection {
                    messages: Some(std::mem::take(&mut picker.selected)),
                    non_decoded: picker.non_decoded,
                };
                if let Err(e) = self.engine.select_messages(selection) {
                    self.engine.error(e);
                }
            }
            self.picker = None;
        }
        if let Some(prompt) = &self.tools_prompt
            && let Some(proceed) = install::show(ctx, &mut self.tools_dialog, prompt)
        {
            if proceed && let Err(error) = prompt.open(ctx) {
                self.engine.error(error);
            }
            self.tools_prompt = None;
        }
        if let Some(message) = self.engine.errors.front()
            && self
                .error_dialog
                .show(ctx, "error", "CyderVis error", message, "", "OK")
                .is_some()
        {
            self.engine.errors.pop_front();
            ctx.request_repaint();
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.exiting && self.editor.is_dirty()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.confirm_exit.is_some() {
                Confirm::window("exit").focus(ctx);
            } else {
                self.confirm_exit = Some(Confirm::default());
            }
        }
        if let Some(confirm) = &mut self.confirm_exit
            && let Some(discard) = confirm.show(
                ctx,
                "exit",
                "Exit CyderVis",
                "Discard unsaved DBC changes?",
                "Keep editing",
                "Discard and exit",
            )
        {
            self.confirm_exit = None;
            if discard {
                self.exiting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                self.editor.open(ctx);
            }
        }
        self.editor.show(ctx, self.confirm_exit.is_some());
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut egui::RawInput) {
        titlebar::resize_input(ctx, input);
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.updates.tick(ctx);
        self.engine.tick();
        if self.engine.tx_stopping()
            || self.engine.connected().is_none()
            || self.imu_armed != Some(self.engine.generation)
            || self.tab != Tab::Imu
        {
            self.imu_armed = None;
        }
        self.interfaces
            .tick(ctx, &mut self.engine, self.tab == Tab::Interface);
        self.tick_peer(ctx);
        self.tx.tick(&mut self.engine);
        self.live.update(&mut self.engine);
        self.panels(ctx);
        self.dialogs(ctx);
        titlebar::resize_cursor(ctx);
        if self.engine.connected().is_some() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(other) = &mut self.other {
            if let Err(e) = self.engine.stop_pair(&other.engine) {
                eprintln!("{e}");
            }
            other.engine.disconnect();
        }
        self.engine.disconnect();
    }
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| ".".into())
}

struct Trace {
    triggers: crate::incident::Config,
    directory: String,
    mode: i32,
    mf4: bool,
    files: Vec<PathBuf>,
    filter: String,
    applied: String,
    table: trace::Table,
}

impl Trace {
    fn new() -> Self {
        Self {
            directory: home().display().to_string(),
            triggers: Default::default(),
            mode: 0,
            mf4: true,
            files: Vec::new(),
            filter: String::new(),
            applied: String::new(),
            table: trace::Table::new(),
        }
    }
    fn ui(&mut self, ui: &mut Ui, engine: &mut Engine) {
        ScrollArea::vertical()
            .id_salt("trace settings")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if engine.connected().is_some() {
                    ui.label(engine.health.description());
                }
                if let Some(warning) = &engine.incomplete {
                    ui.colored_label(ui.visuals().error_fg_color, warning);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label("Time origin");
                    let mut epoch = engine.timeline.epoch;
                    ui.add_enabled_ui(!engine.recording && !engine.incident.armed, |ui| {
                        for (value, label) in [
                            (Epoch::System, "System epoch"),
                            (Epoch::Application, "App time"),
                            (Epoch::Recording, "Restart on recording"),
                        ] {
                            ui.radio_value(&mut epoch, value, label);
                        }
                    });
                    engine.set_epoch(epoch);
                    let badge = match engine.hardware {
                        1 => "Hardware timestamps disabled",
                        2 => "Hardware timestamps waiting",
                        3 => "Hardware timestamping enabled",
                        4 => "Hardware timestamps using host fallback",
                        _ => "",
                    };
                    if !badge.is_empty() {
                        ui.colored_label(
                            if engine.hardware == 3 {
                                ACCENT
                            } else {
                                ui.visuals().warn_fg_color
                            },
                            badge,
                        );
                    }
                });
                ui.horizontal(|ui| {
                    let field = ui.add(
                        TextEdit::singleline(&mut self.filter)
                            .hint_text("candump filter, e.g. 123:7FF,400:700")
                            .desired_width(310.),
                    );
                    if ui.button("Apply filter").clicked()
                        || field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        match engine.filter_trace(&self.filter) {
                            Ok(()) => {
                                self.applied = self.filter.clone();
                            }
                            Err(e) => engine.error(e),
                        }
                    }
                    ui.weak(if self.filter != self.applied {
                        "Unapplied changes"
                    } else if self.applied.is_empty() {
                        "All data frames"
                    } else {
                        "Filter applied"
                    });
                });
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!engine.recording && !engine.incident.armed, |ui| {
                        ui.add(
                            TextEdit::singleline(&mut self.directory)
                                .desired_width((ui.available_width() - 185.).max(210.)),
                        );
                        if ui.button("Recording folder…").clicked()
                            && let Some(folder) = rfd::FileDialog::new()
                                .set_directory(&self.directory)
                                .pick_folder()
                        {
                            self.directory = folder.display().to_string();
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Recording scope");
                    ui.add_enabled_ui(!engine.recording, |ui| {
                        for scope in [Scope::All, Scope::FollowFilters] {
                            ui.radio_value(&mut engine.recording_scope, scope, scope.label());
                        }
                    });
                    ui.weak(match engine.recording_scope {
                        Scope::All => "Includes frames hidden from the display.",
                        Scope::FollowFilters => "Uses the DBC selection and applied trace filter.",
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(!engine.recording, |ui| {
                        let modes = ["Raw frames", "Decoded signals", "Raw + decoded"];
                        egui::ComboBox::from_id_salt("recording mode")
                            .selected_text(modes[self.mode as usize])
                            .show_ui(ui, |ui| {
                                for (i, mode) in modes.into_iter().enumerate() {
                                    ui.selectable_value(&mut self.mode, i as i32, mode);
                                }
                            });
                        ui.radio_value(&mut self.mf4, true, "MF4");
                        ui.radio_value(&mut self.mf4, false, "CSV");
                    });
                    if engine.recording {
                        if ui.button("Stop recording").clicked()
                            && let Err(e) = engine.stop_recording()
                        {
                            engine.error(e);
                        }
                    } else if ui
                        .add_enabled(engine.connected().is_some(), Button::new("Start recording"))
                        .on_disabled_hover_text("Connect to a CAN interface first.")
                        .clicked()
                    {
                        match engine.start_recording(
                            std::path::Path::new(&self.directory),
                            self.mode,
                            if self.mf4 { "mf4" } else { "csv" },
                        ) {
                            Ok(mut paths) => {
                                if !self.mf4 || self.mode == 1 {
                                    paths.push(paths[0].with_extension("events.csv"));
                                }
                                paths.push(session::log_path(&paths[0]));
                                self.files = paths;
                            }
                            Err(e) => engine.error(e),
                        }
                    }
                });
                for path in &self.files {
                    let path = path.display().to_string();
                    ui.add(egui::Label::new(&path).truncate())
                        .on_hover_text(path);
                }
                triggers::ui(ui, engine, &mut self.triggers, &self.directory);
            });
    }
}

#[cfg(test)]
mod tests;
