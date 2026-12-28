//! Shared DBC controls. The native and browser builds provide their file pickers.
use super::*;

impl App {
    pub(super) fn dbc(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .id_salt("dbc settings")
            .show(ui, |ui| {
                ui.heading("Live decoding");
                self.project_panel(ui);
                ui.horizontal_wrapped(|ui| self.dbc_actions(ui));
                self.database_panel(ui);
                let engine = &self.engine;
                if let Some(dbc) = engine.parser.dbc() {
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(path) = &engine.dbc_path {
                        ui.label(path.display().to_string());
                    }
                    #[cfg(target_arch = "wasm32")]
                    ui.label(&self.database);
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
}

pub(super) fn watchlists(
    ui: &mut Ui,
    engine: &mut Engine,
    watches: &mut std::collections::BTreeMap<String, crate::dbc_filter::Selection>,
    watch_name: &mut String,
) {
    if engine.parser.dbc().is_some() {
        ui.collapsing("Message watchlists", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(watch_name).hint_text("Watchlist name"));
                let name = watch_name.trim();
                if ui
                    .add_enabled(
                        !name.is_empty() && name.len() <= 128 && watches.len() < 256,
                        Button::new("Save current selection"),
                    )
                    .clicked()
                {
                    watches.insert(name.to_string(), engine.selection());
                }
            });
            let mut remove = None;
            for (name, selection) in watches.iter() {
                ui.horizontal(|ui| {
                    if ui.button(name).clicked()
                        && let Err(e) = engine.select_messages(selection.clone())
                    {
                        engine.error(e);
                    }
                    if ui.button("Remove").clicked() {
                        remove = Some(name.clone());
                    }
                });
            }
            if let Some(name) = remove {
                watches.remove(&name);
            }
        });
    }
}
