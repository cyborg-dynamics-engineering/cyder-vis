use super::*;
use crate::databases::{Draft, Stage, label};

#[derive(Default)]
pub(super) struct Editor {
    draft: Option<Draft>,
    validated: Option<Stage>,
    error: Option<String>,
}
impl Editor {
    pub fn edit(&mut self, draft: Draft) {
        *self = Self {
            draft: Some(draft),
            ..Default::default()
        };
    }
    fn validate(&mut self) {
        let draft = self.draft.as_ref().unwrap();
        self.validated = None;
        self.error = None;
        match draft.stage() {
            Ok(mut stage) => {
                // Require review again when files may have changed.
                stage.draft.choices.clear();
                self.validated = Some(stage);
            }
            Err(e) => self.error = Some(e),
        }
    }
}

impl App {
    pub(super) fn database_panel(&mut self, ui: &mut Ui) {
        let editor = &mut self.mapping;
        let active = &self.engine.databases;
        if !active.files.is_empty() {
            ui.label(format!(
                "Live bus {} · {}",
                active.draft.active, self.engine.parser.digest
            ));
            for (i, (bus, path)) in active.draft.files.iter().enumerate() {
                let parser = &active.files[i];
                ui.label(format!(
                    "Bus {bus} · {} · version {} · {} messages",
                    path.display(),
                    parser.dbc().unwrap().version.0,
                    parser.dbc().unwrap().messages.len()
                ))
                .on_hover_text(&parser.digest);
            }
            for (&(bus, id), choice) in &active.draft.choices {
                let source = choice.map_or_else(
                    || "Raw only".to_owned(),
                    |i| active.draft.files[i].1.display().to_string(),
                );
                ui.label(format!("Bus {bus} · {} → {source}", label(id)));
            }
        }
        if editor.draft.is_none() {
            let mut failure = None;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Manage databases…").clicked() {
                    editor.edit(active.draft.clone());
                }
                if !active.files.is_empty() && ui.button("Stage reload").clicked() {
                    editor.edit(active.draft.clone());
                    editor.validate();
                }
                if self.engine.parser.dbc().is_some()
                    && ui.button("Use current map in file viewer").clicked()
                {
                    let name = format!(
                        "Bus {} map {}",
                        active.draft.active,
                        &self.engine.parser.digest[..12]
                    );
                    if let Err(e) = self
                        .viewer
                        .use_map(ui.ctx(), self.engine.parser.clone(), name)
                    {
                        failure = Some(e);
                    }
                }
            });
            if let Some(e) = failure {
                self.engine.error(e);
            }
            return;
        }
        ui.separator();
        ui.heading("Review database assignments");
        let draft = editor.draft.as_mut().unwrap();
        let mut dirty = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Decode this interface as");
            if let Some(n) = self.engine.slot {
                ui.label(format!("Bus {n} · changes apply to this slot only"));
            } else {
                for bus in 1..=2 {
                    dirty |= ui
                        .selectable_value(&mut draft.active, bus, format!("Bus {bus}"))
                        .changed();
                }
            }
            if ui.button("Add DBCs…").clicked()
                && let Some(files) = rfd::FileDialog::new()
                    .add_filter("DBC", &["dbc"])
                    .pick_files()
            {
                draft
                    .files
                    .extend(files.into_iter().map(|p| (draft.active, p)));
                dirty = true;
            }
        });
        let mut remove = None;
        for (i, (bus, file)) in draft.files.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                for n in 1..=2 {
                    dirty |= ui.selectable_value(bus, n, format!("Bus {n}")).changed();
                }
                if ui.button("Relink…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("DBC", &["dbc"])
                        .pick_file()
                {
                    *file = path;
                    dirty = true;
                }
                if ui.button("Remove").clicked() {
                    remove = Some(i);
                }
                ui.label(file.display().to_string());
            });
        }
        if let Some(i) = remove {
            draft.files.remove(i);
            dirty = true;
        }
        if dirty {
            editor.validated = None;
            editor.error = None;
        }
        if ui.button("Validate files").clicked() {
            editor.validate();
        }
        let mut apply = false;
        if let Some(stage) = editor.validated.as_mut() {
            let mut resolved = true;
            for (&(bus, id), options) in &stage.conflicts {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("Bus {bus} · {} conflict", label(id)),
                );
                let key = (bus, id);
                for (i, name) in options {
                    if ui
                        .radio(stage.draft.choices.get(&key) == Some(&Some(*i)), name)
                        .clicked()
                    {
                        stage.draft.choices.insert(key, Some(*i));
                    }
                }
                if ui
                    .radio(stage.draft.choices.get(&key) == Some(&None), "Raw only")
                    .clicked()
                {
                    stage.draft.choices.insert(key, None);
                }
                resolved &= stage.draft.choices.contains_key(&key);
            }
            ui.label("Applying stops transmission, invalidates DBC transmit rows and clears decoded plots. Continuous raw recording stays on. Disarm incident capture first.");
            apply = ui
                .add_enabled(
                    resolved && self.picker.is_none() && !self.engine.tx_stopping(),
                    Button::new("Apply validated snapshot"),
                )
                .clicked();
        }
        if apply {
            match editor
                .validated
                .take()
                .unwrap()
                .finish()
                .and_then(|m| self.engine.apply_map(m))
            {
                Ok(()) => {
                    *editor = Default::default();
                    return;
                }
                Err(e) => editor.error = Some(e),
            }
        }
        if let Some(error) = &editor.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if ui.button("Cancel changes").clicked() {
            *editor = Default::default();
        }
    }
}
