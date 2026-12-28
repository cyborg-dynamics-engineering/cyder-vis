//! Shared saved expressions with independent Trace and Receive selections.
use super::*;
use crate::trace_filter::TraceFilter;
use egui::{CursorIcon, Sense};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Trace,
    Receive,
}
impl Target {
    fn name(self) -> &'static str {
        match self {
            Self::Trace => "Trace",
            Self::Receive => "Receive",
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    label: String,
    expression: String,
    #[serde(default)]
    trace: bool,
    #[serde(default)]
    receive: bool,
}

impl Saved {
    fn checked(&mut self, target: Target) -> &mut bool {
        match target {
            Target::Trace => &mut self.trace,
            Target::Receive => &mut self.receive,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Library {
    entries: Vec<Saved>,
    pub(super) receive: String,
}

// Projects remap explicit local adapter prefixes, preserving IDs, FD flags,
// joins and each independent branch of an OR expression.
pub(super) fn portable(expression: &str) -> String {
    expression
        .split('|')
        .map(|part| {
            let (first, rest) = part.trim().split_once(',').unwrap_or((part.trim(), ""));
            let first = first.trim();
            if first.contains([':', '~', '#', '@'])
                || matches!(first, "j" | "J" | "any")
                || (rest.is_empty()
                    && matches!(first.len(), 3 | 8)
                    && first.bytes().all(|c| c.is_ascii_hexdigit()))
            {
                part.trim()
            } else if rest.is_empty() && !first.is_empty() {
                "any"
            } else {
                rest.trim()
            }
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

impl Library {
    pub(super) fn portable(&self) -> Self {
        let mut copy = self.clone();
        copy.receive = portable(&copy.receive);
        for item in &mut copy.entries {
            item.expression = portable(&item.expression);
        }
        copy
    }
    fn selection(&self, target: Target) -> String {
        self.entries
            .iter()
            .filter(|item| match target {
                Target::Trace => item.trace,
                Target::Receive => item.receive,
            })
            .map(|item| item.expression.as_str())
            .collect::<Vec<_>>()
            .join(" | ")
    }
    fn insert(&mut self, label: &str, expression: &str) -> Result<(), String> {
        let label = label.trim();
        let expression = expression.trim();
        if label.is_empty() || label.chars().count() > 80 || label.chars().any(char::is_control) {
            return Err("Enter a label of 1 to 80 characters.".into());
        }
        if self
            .entries
            .iter()
            .any(|s| s.label.to_lowercase() == label.to_lowercase())
        {
            return Err("Choose a different label. That name is already used.".into());
        }
        if expression.is_empty()
            || expression.len() > 4096
            || expression.chars().any(char::is_control)
        {
            return Err("Enter a filter of up to 4096 bytes.".into());
        }
        if self.entries.len() >= 128 {
            return Err("The saved filter list is full (128).".into());
        }
        TraceFilter::parse(expression)?;
        self.entries.push(Saved {
            label: label.into(),
            expression: expression.into(),
            ..Default::default()
        });
        Ok(())
    }
    pub(super) fn validate(&self, trace: &str) -> Result<(), String> {
        let mut seen = Self::default();
        for item in &self.entries {
            seen.insert(&item.label, &item.expression)?;
        }
        TraceFilter::parse(&self.receive)?;
        for (view, applied) in [
            (Target::Trace, trace),
            (Target::Receive, self.receive.as_str()),
        ] {
            let selected = self.selection(view);
            if !selected.is_empty() && selected != applied {
                return Err(format!(
                    "Saved filters do not match the {} selection.",
                    view.name()
                ));
            }
        }
        Ok(())
    }

    fn load(path: &std::path::Path) -> Result<Self, String> {
        use std::io::Read;
        let mut data = vec![];
        std::fs::File::open(path)
            .and_then(|f| f.take(1024 * 1024).read_to_end(&mut data))
            .map_err(|e| e.to_string())?;
        let entries = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        let saved = Self {
            entries,
            ..Default::default()
        };
        saved.validate("")?;
        Ok(saved)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn persist(&self, path: &std::path::Path) -> Result<(), String> {
        let directory = path.parent().ok_or("Choose a saved filter directory.")?;
        std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
        let mut items = self.entries.clone();
        for item in &mut items {
            item.trace = false;
            item.receive = false;
        }
        let mut file = tempfile::NamedTempFile::new_in(directory).map_err(|e| e.to_string())?;
        serde_json::to_writer_pretty(&mut file, &items).map_err(|e| e.to_string())?;
        file.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Controls {
    pub(super) library: Library,
    receive: String,
    target: Option<Target>,
    adding: bool,
    label: String,
    expression: String,
    message: String,
    dragging: Option<usize>,
    local: Option<PathBuf>,
}

impl Trace {
    pub(super) fn inherit_filters(&mut self, original: &Trace) {
        self.filters.local.clone_from(&original.filters.local);
        self.filters
            .library
            .entries
            .clone_from(&original.filters.library.entries);
        for entry in &mut self.filters.library.entries {
            entry.trace = false;
            entry.receive = false;
        }
    }

    // Both buses can write the same on-disk list. Keep the peer's list
    // current without copying the active bus's checkbox state or typed filter.
    pub(super) fn sync_local_filters(
        &mut self,
        engine: &mut Engine,
        original: &Trace,
    ) -> Result<(), String> {
        if self.filters.local.is_none() || self.filters.local != original.filters.local {
            return Ok(());
        }
        let previous = std::mem::take(&mut self.filters.library.entries);
        self.inherit_filters(original);
        self.filters.dragging = None;
        for entry in &mut self.filters.library.entries {
            if let Some(old) = previous.iter().find(|s| s.label == entry.label) {
                entry.trace = old.trace;
                entry.receive = old.receive;
            }
        }
        for target in [Target::Trace, Target::Receive] {
            if previous.iter().any(|s| match target {
                Target::Trace => s.trace,
                Target::Receive => s.receive,
            }) {
                self.apply(engine, target, self.filters.library.selection(target))?;
            }
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn local_filters(&mut self) -> Result<(), String> {
        let path = crate::local_data::directory()?.join("filters.json");
        if path.exists() {
            self.filters.library =
                Library::load(&path).map_err(|e| format!("Cannot open saved filters. {e}"))?;
        }
        self.filters.local = Some(path);
        Ok(())
    }

    pub(super) fn restore_filters(
        &mut self,
        engine: &mut Engine,
        library: Library,
    ) -> Result<(), String> {
        self.filters.receive = library.receive.clone();
        self.filters.library = library;
        self.apply(engine, Target::Receive, self.filters.receive.clone())?;
        self.apply(engine, Target::Trace, self.applied.clone())
    }

    fn apply(
        &mut self,
        engine: &mut Engine,
        target: Target,
        expression: String,
    ) -> Result<(), String> {
        match target {
            Target::Trace => {
                engine.filter_trace(&expression)?;
                self.filter.clone_from(&expression);
                self.applied = expression;
            }
            Target::Receive => {
                engine.receive_filter = if expression.trim().is_empty() {
                    None
                } else {
                    Some(TraceFilter::parse(&expression)?)
                };
                self.filters.receive.clone_from(&expression);
                self.filters.library.receive = expression;
            }
        }
        Ok(())
    }

    fn apply_manual(
        &mut self,
        engine: &mut Engine,
        target: Target,
        expression: String,
    ) -> Result<(), String> {
        self.apply(engine, target, expression)?;
        for item in &mut self.filters.library.entries {
            *item.checked(target) = false;
        }
        Ok(())
    }

    pub(super) fn filter_bar(&mut self, ui: &mut Ui, engine: &mut Engine, target: Target) {
        ui.push_id(target.name(), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                let (text, applied) = match target {
                    Target::Trace => (&mut self.filter, &self.applied),
                    Target::Receive => (&mut self.filters.receive, &self.filters.library.receive),
                };
                let width = (ui.available_width() - 394.).clamp(122., 360.);
                let tip = "Use 123 for a standard ID or 00080302 for an extended ID. \
                           Separate alternatives with |.";
                let response = ui
                    .add(
                        TextEdit::singleline(text)
                            .desired_width(width)
                            .char_limit(65536)
                            .hint_text("CAN ID or filter, e.g. 123:7FF"),
                    )
                    .on_hover_text(tip);
                let mut apply = ui.button("Apply filter").clicked()
                    || response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let open = ui
                    .button("Save filter")
                    .on_hover_text("Save an expression with a label")
                    .clicked();
                let show = ui.button("Saved filters").clicked();
                if ui
                    .add_enabled(
                        !applied.is_empty() || !text.is_empty(),
                        Button::new("Clear"),
                    )
                    .clicked()
                {
                    text.clear();
                    apply = true;
                }
                if ui.available_width() > 105. {
                    let n = self
                        .filters
                        .library
                        .entries
                        .iter()
                        .filter(|item| match target {
                            Target::Trace => item.trace,
                            Target::Receive => item.receive,
                        })
                        .count();
                    if *text != *applied {
                        ui.weak("Not applied");
                    } else if n > 0 {
                        ui.colored_label(ACCENT, format!("{n} selected"));
                    } else if !applied.is_empty() {
                        ui.colored_label(ACCENT, "Filter applied");
                    }
                }
                if open || show {
                    self.filters.target = Some(target);
                    self.filters.adding = open;
                    self.filters.label.clear();
                    self.filters.expression.clone_from(text);
                    self.filters.message.clear();
                    self.filters.dragging = None;
                }
                if apply {
                    let expression = text.clone();
                    if let Err(e) = self.apply_manual(engine, target, expression) {
                        engine.error(e);
                    }
                }
            });
        });

        ui.add_space(4.);
    }

    /// Returns true when labels, expressions or their order have changed.
    pub(super) fn filter_window(&mut self, ctx: &Context, engine: &mut Engine) -> bool {
        let Some(target) = self.filters.target else {
            return false;
        };
        let mut open = true;
        let old = self.filters.library.clone();
        let mut edited = false;
        let mut done = false;
        egui::Window::new(format!("Saved filters · {}", target.name()))
            .id(egui::Id::new("saved CAN filters"))
            .open(&mut open)
            .collapsible(false)
            .min_width(446.)
            .default_width(560.)
            .show(ctx, |ui| {
                let panel = &mut self.filters;
                if panel.adding {
                    ui.label("Label");
                    let label = ui.add(
                        TextEdit::singleline(&mut panel.label)
                            .hint_text("e.g. Motor speed")
                            .char_limit(80)
                            .desired_width(f32::INFINITY),
                    );
                    if label.gained_focus() {
                        panel.message.clear();
                    }
                    ui.label("CAN ID or candump expression");
                    let input = ui.add(
                        TextEdit::singleline(&mut panel.expression)
                            .hint_text("123:7FF")
                            .char_limit(4096)
                            .desired_width(f32::INFINITY),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked()
                            || input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            match panel.library.insert(&panel.label, &panel.expression) {
                                Ok(()) => {
                                    panel.adding = false;
                                    panel.message.clear();
                                    edited = true;
                                }
                                Err(e) => panel.message = e,
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            panel.adding = false;
                            panel.message.clear();
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        if ui.button("+ New filter").clicked() {
                            panel.label.clear();
                            panel.expression.clear();
                            panel.adding = true;
                            panel.message.clear();
                        }
                        if ui.button("Deselect all").clicked() {
                            for item in &mut panel.library.entries {
                                *item.checked(target) = false;
                            }
                        }
                    });
                }
                if !panel.message.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &panel.message);
                }
                ui.add_space(3.);
                ui.weak(format!(
                    "{} shows frames matching any checked filter. The list is shared with {}.",
                    target.name(),
                    if target == Target::Trace {
                        "Receive"
                    } else {
                        "Trace"
                    }
                ));
                ui.separator();
                let label_width = (ui.available_width() * 0.32).max(114.);
                ui.horizontal(|ui| {
                    ui.add_space(62.);
                    ui.add_sized(
                        [label_width, 20.],
                        egui::Label::new(RichText::new("Label").strong()).truncate(),
                    );
                    ui.add_sized(
                        [(ui.available_width() - 42.).max(74.), 20.],
                        egui::Label::new(RichText::new("Filter").strong()).truncate(),
                    );
                });
                let mut remove = None;
                let mut swap = None;
                ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() * 0.39).max(84.))
                    .show(ui, |ui| {
                        if panel.library.entries.is_empty() {
                            ui.weak("No saved filters. Choose New filter to add one.");
                        }
                        for (index, item) in panel.library.entries.iter_mut().enumerate() {
                            let row = ui
                                .push_id(index, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.set_min_height(29.);
                                        let (rect, handle) =
                                            ui.allocate_exact_size(vec2(20., 25.), Sense::drag());
                                        if handle.drag_started() {
                                            panel.dragging = Some(index);
                                        }
                                        let col = if panel.dragging == Some(index) {
                                            ACCENT
                                        } else {
                                            ui.visuals().weak_text_color()
                                        };
                                        for x in [-2.5, 2.5] {
                                            for y in [-5., 0., 5.] {
                                                ui.painter().circle_filled(
                                                    rect.center() + vec2(x, y),
                                                    1.35,
                                                    col,
                                                );
                                            }
                                        }
                                        handle
                                            .on_hover_cursor(CursorIcon::Grab)
                                            .on_hover_text("Drag to reorder");
                                        ui.checkbox(item.checked(target), "");
                                        if ui
                                            .add_sized(
                                                [label_width, 24.],
                                                egui::Label::new(&item.label)
                                                    .truncate()
                                                    .sense(Sense::click()),
                                            )
                                            .on_hover_text(&item.label)
                                            .clicked()
                                        {
                                            let checked = item.checked(target);
                                            *checked = !*checked;
                                        }
                                        let w = (ui.available_width() - 42.).max(74.);
                                        ui.add_sized(
                                            [w, 24.],
                                            egui::Label::new(
                                                RichText::new(&item.expression).monospace(),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(&item.expression);
                                        if ui
                                            .button("X")
                                            .on_hover_text("Delete from both lists")
                                            .clicked()
                                        {
                                            remove = Some(index);
                                        }
                                    })
                                })
                                .response
                                .rect;
                            if let Some(from) = panel.dragging
                                && let Some(pointer) = ui.ctx().pointer_interact_pos()
                                && row.y_range().contains(pointer.y)
                                && from != index
                            {
                                ui.painter().hline(
                                    row.x_range(),
                                    if index > from {
                                        row.bottom()
                                    } else {
                                        row.top()
                                    },
                                    Stroke::new(2_f32, ACCENT),
                                );
                                if ui.input(|i| i.pointer.any_released()) {
                                    swap = Some((from, index));
                                }
                            }
                        }
                    });
                if ui.input(|i| !i.pointer.primary_down()) {
                    panel.dragging = None;
                }
                if let Some(index) = remove {
                    panel.library.entries.remove(index);
                    edited = true;
                    panel.dragging = None;
                }
                if let Some((from, to)) = swap {
                    let moved = panel.library.entries.remove(from);
                    panel.library.entries.insert(to, moved);
                    edited = true;
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.weak("Drag the grip to reorder. X deletes a filter.");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        done = ui.button("Done").clicked();
                    });
                });
            });
        for view in [Target::Trace, Target::Receive] {
            let current = self.filters.library.selection(view);
            if current != old.selection(view)
                && let Err(e) = self.apply(engine, view, current)
            {
                self.filters.library = old;
                self.filters.message = e;
                return false;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if edited
            && let Some(path) = &self.filters.local
            && let Err(e) = self.filters.library.persist(path)
        {
            self.filters.message = format!("Could not save filters on disk. {e}");
        }
        if done
            || !open
            || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.filters.target = None;
            self.filters.dragging = None;
        }
        edited
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_bus_filters_keep_peer_checks_and_cannot_resurrect_a_deleted_filter() {
        let mut first = Trace::new();
        first.filters.local = Some("filters.json".into());
        first.filters.library.insert("Voltage", "123").unwrap();
        let mut peer = Trace::new();
        peer.inherit_filters(&first);
        let mut engine = Engine::new().unwrap();
        peer.filters.library.entries[0].receive = true;
        peer.apply(&mut engine, Target::Receive, "123".into())
            .unwrap();
        first.filters.library.insert("Temperature", "124").unwrap();
        first.filters.library.entries[1].trace = true;
        peer.sync_local_filters(&mut engine, &first).unwrap();
        assert_eq!(peer.filters.library.entries.len(), 2);
        assert_eq!(peer.filters.library.receive, "123");
        assert!(peer.applied.is_empty());
        first.filters.library.entries.remove(0);
        peer.sync_local_filters(&mut engine, &first).unwrap();
        assert!(engine.receive_filter.is_none());
        assert_eq!(peer.filters.library.entries.len(), 1);
    }

    #[test]
    fn local_library_persists_order_and_expressions_without_enabling_filters() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("filters.json");
        let mut library = Library::default();
        library.insert("Power", "can0,123:7FF").unwrap();
        library.insert("Speed", "00080302").unwrap();
        assert!(library.insert(" speed ", "123").is_err());
        assert!(library.insert("Bad", "123 | ").is_err());
        library.entries.swap(0, 1);
        library.entries[0].receive = true;
        library.entries[1].trace = true;
        library.receive = "00080302".into();
        assert!(library.validate("123").is_err());
        library.validate("can0,123:7FF").unwrap();
        library.persist(&path).unwrap();
        let saved = Library::load(&path).unwrap();
        assert_eq!(saved.entries[0].label, "Speed");
        assert_eq!(saved.entries[1].expression, "can0,123:7FF");
        assert!(saved.selection(Target::Trace).is_empty());
        assert!(saved.selection(Target::Receive).is_empty());
        assert_eq!(
            portable("can0,123:7FF | 00080302 | @fd | can1,123~700,j"),
            "123:7FF | 00080302 | @fd | 123~700,j"
        );
    }
}
