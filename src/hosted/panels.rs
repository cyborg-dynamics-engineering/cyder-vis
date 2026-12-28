//! Browser file pickers and downloads around the shared desktop panels.
use super::*;
use egui::{Align2, FontId};
const MANUAL: &str = "https://cyborg-dynamics-engineering.github.io/cyder-vis/";
const REPO: &str = "https://github.com/cyborg-dynamics-engineering/cyder-vis";

#[derive(Default)]
pub(super) struct Project {
    // Keep the dashboard editable after stopping, but never apply its
    // example DBC or transmit drafts to a newly opened bus or recording.
    pub bundled: bool,
    pub example: Option<motion::Demo>,
    pub split: Option<workspace::Split>,
    pub panel: f32,
    pub name: String,
    pub watches: BTreeMap<String, dbc_filter::Selection>,
    watch_name: String,
}

#[derive(Default)]
pub(super) struct Trace {
    pub(super) table: trace::Table,
    pub(super) settings_open: Option<bool>,
    pub(super) filter: String,
    pub(super) applied: String,
    pub(super) filters: filters::Controls,
    pub(super) export: bool,
}

impl Trace {
    pub(super) fn ui(&mut self, ui: &mut Ui, engine: &mut Engine) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Time origin");
            ui.radio_value(
                &mut engine.timeline.epoch,
                timestamps::Epoch::Application,
                "App time",
            );
            ui.weak("Browser timestamps · Most recent 100,000 frames");
        });
        ui.horizontal(|ui| {
            ui.label("Recording folder");
            ui.weak("Browser downloads");
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Raw frames");
            ui.label("candump");
            if ui
                .add_enabled(engine.can_export(), Button::new("Save CAN log"))
                .on_hover_text("Save the unfiltered USB capture")
                .clicked()
            {
                self.export = true;
            }
            ui.hyperlink_to(
                "MF4 recording in the local app",
                format!("{MANUAL}record.html"),
            );
        });
    }
}

impl Workspace {
    pub(super) fn browser_help(&mut self, ui: &mut Ui) {
        if ui
            .add(
                Button::new(
                    RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                        .size(12.)
                        .strong(),
                )
                .corner_radius(5),
            )
            .clicked()
        {
            ui.ctx()
                .open_url(egui::OpenUrl::new_tab(format!("{REPO}/releases")));
        }
        let q = ui
            .add_sized([25., 25.], Button::new("").frame(false))
            .on_hover_text("About CyderVis");
        let center = q.rect.center();
        ui.painter().circle_filled(
            center,
            8.5,
            if q.hovered() {
                ACCENT
            } else {
                ui.visuals().text_color()
            },
        );
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            "?",
            FontId::proportional(14.),
            BAR,
        );
        if q.clicked() {
            self.about = true;
        }
        if ui.button("Report an issue").clicked() {
            ui.ctx()
                .open_url(egui::OpenUrl::new_tab(format!("{REPO}/issues/new")));
        }
    }
    pub(super) fn browser_menu(&mut self, ui: &mut Ui, _compact: bool) {
        if ui.button("DBC settings").clicked() {
            self.activate(Tab::Dbc);
            ui.close();
        }
        if !self.database.is_empty() {
            ui.weak(&self.database);
        }
        self.dbc_actions(ui);
        if ui.button("Open DBC tool…").clicked() {
            self.editor.open(ui.ctx());
            ui.close();
        }
        ui.separator();
        if ui.button("Open files…").clicked() {
            self.action = "open".into();
            ui.close();
        }
        if ui.button("Open project…").clicked() {
            self.action = "project".into();
            ui.close();
        }
        if ui
            .button("Save project as…")
            .on_hover_text(
                "Download the dashboard and split tabs without bus settings or TX drafts",
            )
            .clicked()
        {
            self.action = "save".into();
            ui.close();
        }
        if self.can_export() && ui.button("Save CAN log").clicked() {
            self.action = "capture".into();
            ui.close();
        }
        self.example_button(ui);
        ui.separator();
        ui.hyperlink_to("User manual", MANUAL);
        ui.hyperlink_to("Desktop downloads", DOWNLOADS);
    }
    pub(super) fn start_files(&mut self, ui: &mut Ui) {
        if ui
            .button("Open files…")
            .on_hover_text("Open a candump log, DBC or project")
            .clicked()
        {
            self.action = "open".into();
        }
        if ui.button("Open project…").clicked() {
            self.action = "project".into();
        }
        if ui.button("Load DBC file…").clicked() {
            self.action = "dbc".into();
        }
        if ui.button("Open DBC tool…").clicked() {
            self.editor.open(ui.ctx());
        }
        ui.hyperlink_to("User manual", MANUAL);
    }
    pub(super) fn snapshot_button(&mut self, ui: &mut Ui) {
        if ui
            .add_enabled(self.can_open_example(), Button::new("Open snapshot"))
            .on_hover_text("Open the fixed 12-second example used in the guides.")
            .clicked()
            && let Err(error) = self.example(false)
        {
            self.engine.error(error);
        }
    }
    pub(super) fn example_button(&mut self, ui: &mut Ui) {
        if ui
            .add_enabled(
                self.can_open_example(),
                Button::new("Try dashboard example"),
            )
            .clicked()
        {
            if let Err(error) = self.demo() {
                self.engine.error(error);
            }
            if egui::Popup::is_any_open(ui.ctx()) {
                ui.close();
            }
        }
    }
    pub(super) fn dbc_actions(&mut self, ui: &mut Ui) {
        if ui.button("Load DBC file…").clicked() {
            self.action = "dbc".into();
        }
        if ui
            .add_enabled(!self.database.is_empty(), Button::new("Clear DBC"))
            .clicked()
        {
            self.tx.stop_all(&mut self.engine);
            self.engine.parser = Default::default();
            self.engine.dbc_generation += 1;
            self.engine.plotted.clear();
            self.engine.redecode();
            self.live = Default::default();
            self.database.clear();
            self.project.watches.clear();
        }
        if ui
            .add_enabled(!self.database.is_empty(), Button::new("Filter…"))
            .clicked()
        {
            self.filter_open = true;
        }
    }
    pub(super) fn project_panel(&mut self, ui: &mut Ui) {
        if !self.project.name.is_empty() {
            ui.label(format!("Project · {}", self.project.name));
        }
        decoding::watchlists(
            ui,
            &mut self.engine,
            &mut self.project.watches,
            &mut self.project.watch_name,
        );
    }
    pub(super) fn database_panel(&mut self, ui: &mut Ui) {
        if let Some(dbc) = self.engine.parser.dbc() {
            ui.label(format!("Live bus 1 · {}", self.engine.parser.digest));
            ui.label(format!(
                "Bus 1 · {} · version {} · {} messages",
                self.database,
                dbc.version.0,
                dbc.messages.len()
            ));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Manage databases…").clicked() {
                    self.library_open = true;
                }
                if ui.button("Reload DBC…").clicked() {
                    self.action = "dbc".into();
                }
            });
        }
    }
    pub(super) fn dialogs(&mut self, ctx: &Context) {
        if self.trace.export {
            self.trace.export = false;
            if self.can_export() {
                self.action = "capture".into();
            }
        }
        egui::Window::new("About CyderVis")
            .open(&mut self.about)
            .show(ctx, |ui| {
                ui.heading("CyderVis");
                ui.label("WebAssembly · Classical CAN over WebUSB");
                ui.hyperlink_to("User manual", MANUAL);
                ui.hyperlink_to("Source", REPO);
                ui.hyperlink_to("Licences", "https://app.cydervis.com/licences.txt");
            });
        if !self.engine.message.is_empty() {
            egui::Window::new("CyderVis")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    ui.set_max_width(490.);
                    ui.colored_label(ui.visuals().warn_fg_color, &self.engine.message);
                    if ui.button("Dismiss").clicked() {
                        self.engine.message.clear();
                    }
                });
        }
        let Some(dbc) = self.engine.parser.dbc() else {
            return;
        };
        egui::Window::new("Manage databases")
            .open(&mut self.library_open)
            .show(ctx, |ui| {
                ui.label("One DBC is active in this tab.");
                ui.strong(&self.database);
                if ui.button("Replace DBC…").clicked() {
                    self.action = "dbc".into();
                }
                ScrollArea::vertical().max_height(380.).show(ui, |ui| {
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
                                    ui.label(format!(
                                        "{}   start {}   {} bits    × {} + {}    {}",
                                        s.name, s.start_bit, s.size, s.factor, s.offset, s.unit
                                    ));
                                }
                            },
                        );
                    }
                });
            });
        if !self.filter_open {
            return;
        }
        let mut selection = self.engine.dbc_filter.selection().clone();
        let mut apply = false;
        egui::Window::new("Filter messages")
            .open(&mut self.filter_open)
            .show(ctx, |ui| {
                ui.checkbox(&mut selection.non_decoded, "Include non-decoded frames");
                ui.horizontal(|ui| {
                    if ui.button("Select all").clicked() {
                        selection.messages = None;
                    }
                    if ui.button("Select none").clicked() {
                        selection.messages = Some(Default::default());
                    }
                });
                ScrollArea::vertical().max_height(365.).show(ui, |ui| {
                    for m in &dbc.messages {
                        let mut enabled = selection
                            .messages
                            .as_ref()
                            .is_none_or(|s| s.contains(&m.name));
                        if ui.checkbox(&mut enabled, &m.name).changed() {
                            let names = selection.messages.get_or_insert_with(|| {
                                dbc.messages.iter().map(|m| m.name.clone()).collect()
                            });
                            if enabled {
                                names.insert(m.name.clone());
                            } else {
                                names.remove(&m.name);
                            }
                        }
                    }
                });
                apply = ui.button("Apply").clicked();
            });
        if apply {
            self.filter_open = false;
        }
        if selection.messages != self.engine.dbc_filter.selection().messages
            || selection.non_decoded != self.engine.dbc_filter.selection().non_decoded
        {
            if let Err(e) = self.engine.dbc_filter.set_selection(selection) {
                self.engine.error(e);
            }
            self.engine.sync_trace();
        }
    }
}
