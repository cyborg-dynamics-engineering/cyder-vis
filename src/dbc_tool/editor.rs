use super::form::{Form, Selection};
use super::{Document, EMPTY, Message, Result, Signal, generate, parse, validate};
use crate::popup::{Confirm, Popup};
use egui::{Button, Context, ScrollArea, TextEdit, Ui, mutex::Mutex};
use std::collections::HashSet;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const EDITOR: Popup = Popup::new("dbc_editor", [1000.0, 650.0], [640.0, 380.0]);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    New,
    Open,
    Close,
    Save,
    SaveAs,
    Validate,
    ToggleMode,
    Apply,
    Revert,
    Select(Selection),
    AddMessage,
    AddSignal,
    Delete,
}

/// The viewport callback can run without a redraw of the main CAN window.
#[derive(Clone, Default)]
pub struct Editor {
    state: Arc<Mutex<EditorState>>,
}

impl Editor {
    pub fn promote(
        &self,
        ctx: &Context,
        id: crate::engine::Id,
        len: usize,
        field: &crate::probe::Field,
    ) -> Result<()> {
        let mut state = self.state.lock();
        state.propose(id, len, field)?;
        state.visible = true;
        EDITOR.focus(ctx);
        ctx.request_repaint_of(egui::ViewportId::ROOT);
        Ok(())
    }
    pub fn open(&mut self, ctx: &Context) {
        let mut state = self.state.lock();
        if state.visible {
            if state.confirmation.is_some() {
                Confirm::window("dbc_confirmation").focus(ctx);
            } else {
                EDITOR.focus(ctx);
            }
        }
        state.visible = true;
    }

    #[cfg(target_arch = "wasm32")]
    pub fn take_action(&self) -> Option<&'static str> {
        self.state.lock().file_request.take()
    }
    #[cfg(target_arch = "wasm32")]
    pub fn download(&self) -> String {
        let mut state = self.state.lock();
        state.status = Ok("Download requested. Keep the downloaded copy before closing.".into());
        state.source.clone()
    }
    #[cfg(target_arch = "wasm32")]
    pub fn import(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        self.state
            .lock()
            .load_text(Path::new(name), crate::can_parser::decode_dbc(bytes))
    }
    pub fn is_dirty(&self) -> bool {
        self.state.lock().is_dirty()
    }

    pub fn show(&mut self, ctx: &Context, exit_pending: bool) {
        let title = {
            let state = self.state.lock();
            if !state.visible {
                return;
            }
            state.title()
        };
        let shared = Arc::clone(&self.state);
        EDITOR.show(ctx, title, move |ui, close_requested| {
            let mut state = shared.lock();
            if !state.visible {
                return false;
            }
            let previous = state.title();
            // The exit decision applies to this particular unsaved document.
            // Do not allow a second edit or discard while waiting for it.
            if exit_pending {
                ui.disable();
                if close_requested {
                    Confirm::window("exit").focus(ui.ctx());
                }
            }
            state.draw(ui, close_requested);
            let next = state.title();
            if state.visible && next != previous && !ui.ctx().embed_viewports() {
                // Update immediately even when the parent is occluded.
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Title(next));
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
            state.visible
        });
    }
}

struct EditorState {
    #[cfg(target_arch = "wasm32")]
    file_request: Option<&'static str>,
    visible: bool,
    path: Option<PathBuf>,
    source: String,
    raw: bool,
    document: Document,
    rows: Vec<Selection>,
    reveal: bool,
    form: Form,
    pending: bool,
    unsaved: bool,
    confirmation: Option<Action>,
    confirm: Confirm,
    status: Result<String>,
    // Separate undo histories between files and between regenerated forms.
    generation: u64,
}

impl Default for EditorState {
    fn default() -> Self {
        let document = parse(EMPTY).expect("the built-in DBC template must parse");
        Self {
            #[cfg(target_arch = "wasm32")]
            file_request: None,
            visible: false,
            path: None,
            source: EMPTY.into(),
            raw: false,
            form: Form::load(&document, Selection::Database),
            document,
            rows: vec![Selection::Database],
            reveal: false,
            pending: false,
            unsaved: false,
            confirmation: None,
            confirm: Confirm::default(),
            status: Ok("New database".into()),
            generation: 0,
        }
    }
}

impl EditorState {
    fn propose(
        &mut self,
        id: crate::engine::Id,
        len: usize,
        field: &crate::probe::Field,
    ) -> Result<()> {
        if self.pending || self.raw || self.confirmation.is_some() {
            return Err("Finish the current form or raw edit in the DBC editor first.".into());
        }
        if !(1..=64).contains(&len) {
            return Err("Choose a payload of 1–64 bytes.".into());
        }
        field.value(&[0; 64][..len])?;
        let mut doc = self.document.clone();
        let mi = doc
            .messages
            .iter()
            .position(|m| m.id == id.0 && m.extended == id.1)
            .unwrap_or_else(|| {
                let i = doc.messages.len();
                doc.messages.push(Message {
                    origin: None,
                    id: id.0,
                    extended: id.1,
                    name: format!(
                        "Frame_{}_{:X}",
                        if id.1 { "Extended" } else { "Standard" },
                        id.0
                    ),
                    size: len as u64,
                    transmitter: "Vector__XXX".into(),
                    comment: String::new(),
                    signals: Vec::new(),
                });
                i
            });
        let message = &mut doc.messages[mi];
        let si = message.signals.len();
        message.signals.push(Signal {
            origin: None,
            name: field.name.clone(),
            start_bit: field.start,
            size: field.width,
            little_endian: field.little,
            signed: field.signed,
            factor: field.factor,
            offset: field.offset,
            min: 0.,
            max: 0.,
            unit: field.unit.clone(),
            receivers: vec!["Vector__XXX".into()],
            multiplex: String::new(),
            value_type: "integer".into(),
            comment: String::new(),
            values: vec![],
        });
        validate(&doc)?;
        self.accept(doc, Selection::Signal(mi, si))
    }
    fn is_dirty(&self) -> bool {
        self.pending || self.unsaved
    }

    fn select(&mut self, selected: Selection) {
        self.form = Form::load(&self.document, selected);
        self.pending = false;
        self.generation += 1;
    }

    fn install(&mut self, document: Document, selected: Selection) {
        self.rows.clear();
        self.rows.push(Selection::Database);
        for (mi, message) in document.messages.iter().enumerate() {
            self.rows.push(Selection::Message(mi));
            self.rows
                .extend((0..message.signals.len()).map(|si| Selection::Signal(mi, si)));
        }
        self.document = document;
        self.select(selected);
        self.reveal = true;
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn load(&mut self, path: &Path) -> Result<()> {
        if path
            .metadata()
            .is_ok_and(|meta| meta.len() > 16 * 1024 * 1024)
        {
            return Err("DBC files must be no larger than 16 MiB.".into());
        }
        let text =
            crate::can_parser::read_dbc(path).map_err(|e| format!("Cannot open DBC: {e}"))?;
        self.load_text(path, text)
    }
    fn load_text(&mut self, path: &Path, text: String) -> Result<()> {
        let doc = parse(&text)?;
        self.status = validate(&doc).map(|_| "DBC loaded".into());
        self.install(doc, Selection::Database);
        self.source = text;
        self.path = Some(path.to_owned());
        self.unsaved = false;
        self.raw = false;
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn dialog(&self) -> rfd::FileDialog {
        let mut dialog = rfd::FileDialog::new().add_filter("CAN database", &["dbc"]);
        if let Some(dir) = self
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_owned)
            .or_else(std::env::home_dir)
        {
            dialog = dialog.set_directory(dir);
        }
        dialog
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_to(&mut self, path: &Path) -> Result<()> {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dbc"))
        {
            return Err("Save the database with a .dbc extension.".into());
        }
        self.sync()?;
        // Use the same filesystem so the destination changes only after a complete write.
        let mut out = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))
            .map_err(|e| format!("Cannot create DBC: {e}"))?;
        out.write_all(self.source.as_bytes())
            .and_then(|()| out.as_file().sync_all())
            .map_err(|e| format!("Cannot write DBC: {e}"))?;
        out.persist(path)
            .map_err(|e| format!("Cannot save DBC: {e}"))?;
        self.path = Some(path.to_owned());
        self.unsaved = false;
        self.status = Ok("DBC saved".into());
        Ok(())
    }

    /// Reparse after generation so subsequent changes refer to the latest
    /// message IDs and signal names when remapping attributes.
    fn accept(&mut self, candidate: Document, selected: Selection) -> Result<()> {
        let text = generate(&candidate, &self.source)?;
        let document = parse(&text)?;
        self.install(document, selected);
        self.unsaved |= self.source != text;
        self.source = text;
        self.status = Ok("Changes applied".into());
        Ok(())
    }

    fn sync(&mut self) -> Result<()> {
        if self.raw {
            let doc = parse(&self.source)?;
            self.install(doc, Selection::Database);
        } else if self.pending {
            let mut candidate = self.document.clone();
            self.form.apply(&mut candidate)?;
            self.accept(candidate, self.form.selection())?;
        }
        Ok(())
    }

    fn request(&mut self, action: Action) {
        if action == Action::Delete
            || (self.is_dirty() && matches!(action, Action::Close | Action::Open | Action::New))
        {
            self.confirmation = Some(action);
        } else {
            self.execute(action);
        }
    }

    fn execute(&mut self, action: Action) {
        if let Err(error) = self.execute_inner(action) {
            self.status = Err(error);
        }
    }

    fn execute_inner(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Close | Action::New => {
                *self = Self {
                    visible: action == Action::New,
                    generation: self.generation + 1,
                    ..Self::default()
                };
            }
            #[cfg(target_arch = "wasm32")]
            Action::Open => self.file_request = Some("edit-dbc"),
            #[cfg(target_arch = "wasm32")]
            Action::Save | Action::SaveAs => {
                self.sync()?;
                self.file_request = Some("save-dbc");
            }
            #[cfg(not(target_arch = "wasm32"))]
            Action::Open => {
                if let Some(path) = self.dialog().pick_file() {
                    self.load(&path)?;
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Action::Save | Action::SaveAs => {
                if let Some(path) = self.path.clone().filter(|_| action == Action::Save) {
                    return self.save_to(&path);
                }
                let name = self
                    .path
                    .as_deref()
                    .and_then(Path::file_name)
                    .and_then(|n| n.to_str())
                    .unwrap_or("Untitled.dbc");
                if let Some(mut path) = self.dialog().set_file_name(name).save_file() {
                    if path.extension().is_none() {
                        path.set_extension("dbc");
                    }
                    self.save_to(&path)?;
                }
            }
            Action::Validate => {
                self.sync()?;
                validate(&self.document)?;
                self.status = Ok("DBC is valid".into());
            }
            Action::ToggleMode => {
                self.sync()?;
                self.raw = !self.raw;
                self.status = if self.raw {
                    Ok("Raw DBC source".into())
                } else {
                    validate(&self.document).map(|_| "Decoded editor".into())
                };
            }
            Action::Apply => self.sync()?,
            Action::Revert => {
                self.select(self.form.selection());
                self.status = Ok("Form changes discarded".into());
            }
            Action::Select(selection) => {
                self.sync()?;
                self.select(selection);
            }
            Action::AddMessage | Action::AddSignal | Action::Delete => {
                self.sync()?;
                let mut candidate = self.document.clone();
                let next = match action {
                    Action::AddMessage => add_message(&mut candidate)?,
                    Action::AddSignal => {
                        let parent = self
                            .form
                            .selection()
                            .message()
                            .ok_or("Select a message first.")?;
                        add_signal(&mut candidate, parent)?
                    }
                    _ => match self.form.selection() {
                        Selection::Signal(mi, si) => {
                            candidate.messages[mi].signals.remove(si);
                            Selection::Message(mi)
                        }
                        Selection::Message(mi) => {
                            candidate.messages.remove(mi);
                            Selection::Database
                        }
                        Selection::Database => {
                            return Err("Select a message or signal first.".into());
                        }
                    },
                };
                self.accept(candidate, next)?;
            }
        }
        Ok(())
    }

    fn title(&self) -> String {
        let name = self
            .path
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or("Untitled.dbc");
        let marker = if self.is_dirty() { " *" } else { "" };
        format!("DBC tool  ·  {name}{marker}")
    }

    fn draw(&mut self, ui: &mut Ui, close_requested: bool) {
        let mut command = None;
        ui.add_enabled_ui(self.confirmation.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, action) in [
                    ("New DBC", Action::New),
                    ("Open DBC…", Action::Open),
                    ("Save", Action::Save),
                    ("Save as…", Action::SaveAs),
                    ("Validate", Action::Validate),
                ] {
                    if ui.button(label).clicked() {
                        command = Some(action);
                    }
                }
                ui.separator();
                let decoded = ui.selectable_label(!self.raw, "Decoded editor").clicked();
                let raw = ui.selectable_label(self.raw, "Raw DBC").clicked();
                if decoded && self.raw || raw && !self.raw {
                    command = Some(Action::ToggleMode);
                }
            });
            if let Some(path) = &self.path {
                let text = path.display().to_string();
                ui.add(egui::Label::new(egui::RichText::new(&text).weak()).truncate())
                    .on_hover_text(text);
            }
            match &self.status {
                Ok(message) => {
                    ui.weak(message);
                }
                Err(error) => {
                    ScrollArea::vertical()
                        .id_salt("errors")
                        .max_height(72.0)
                        .show(ui, |ui| {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        });
                }
            }
            ui.separator();
            if self.raw {
                self.unsaved |= ui
                    .push_id(self.generation, |ui| raw_editor(ui, &mut self.source))
                    .inner;
            } else {
                self.decoded(ui, &mut command);
            }
        });
        if !ui.is_enabled() {
            return;
        }
        if self.confirmation.is_none() {
            if close_requested {
                self.request(Action::Close);
            } else if let Some(action) = command {
                self.request(action);
            }
        }
        let Some(action) = self.confirmation else {
            return;
        };
        if close_requested {
            Confirm::window("dbc_confirmation").focus(ui.ctx());
        }
        let (title, message, accept) = if action == Action::Delete {
            (
                "Delete definition?",
                "Delete the selected definition and its associated metadata?",
                "Delete",
            )
        } else {
            (
                "Unsaved DBC changes",
                "Discard unsaved changes to this database?",
                "Discard changes",
            )
        };
        if let Some(confirmed) = self.confirm.show(
            ui.ctx(),
            "dbc_confirmation",
            title,
            message,
            "Cancel",
            accept,
        ) {
            self.confirmation = None;
            if confirmed {
                self.execute(action);
            }
            ui.ctx().request_repaint();
        }
    }

    fn decoded(&mut self, ui: &mut Ui, command: &mut Option<Action>) {
        let selection = self.form.selection();
        ui.horizontal_wrapped(|ui| {
            if ui.button("+ Message").clicked() {
                *command = Some(Action::AddMessage);
            }
            ui.add_enabled_ui(selection != Selection::Database, |ui| {
                if ui.button("+ Signal").clicked() {
                    *command = Some(Action::AddSignal);
                }
                if ui.button("Delete").clicked() {
                    *command = Some(Action::Delete);
                }
            });
            ui.separator();
            ui.add_enabled_ui(self.pending, |ui| {
                if ui.button("Apply changes").clicked() {
                    *command = Some(Action::Apply);
                }
                if ui.button("Revert form").clicked() {
                    *command = Some(Action::Revert);
                }
            });
        });
        let height = ui.available_height();
        let nav_width = (ui.available_width() * 0.32).clamp(196.0, 400.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(nav_width, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    let row_height = ui.spacing().interact_size.y.max(22.0);
                    let mut scroll = ScrollArea::vertical().id_salt("tree").auto_shrink(false);
                    if std::mem::take(&mut self.reveal)
                        && let Some(line) = self.rows.iter().position(|s| *s == selection)
                    {
                        let y = (row_height + ui.spacing().item_spacing.y) * line as f32;
                        scroll = scroll.vertical_scroll_offset((y - height * 0.5).max(0.0));
                    }
                    scroll.show_rows(ui, row_height, self.rows.len(), |ui, range| {
                        for &item in &self.rows[range] {
                            let text = match item {
                                Selection::Database => "Database / Nodes".to_owned(),
                                Selection::Message(i) => {
                                    let m = &self.document.messages[i];
                                    format!(
                                        "{}  ·  0x{:X}{}",
                                        m.name,
                                        m.id,
                                        if m.extended { " EXT" } else { "" }
                                    )
                                }
                                Selection::Signal(i, j) => {
                                    let signal = &self.document.messages[i].signals[j];
                                    format!("     {}  ·  {} bits", signal.name, signal.size)
                                }
                            };
                            let button = Button::selectable(selection == item, &text).truncate();
                            if ui
                                .add(button.min_size(egui::vec2(ui.available_width(), row_height)))
                                .on_hover_text(text)
                                .clicked()
                                && selection != item
                            {
                                *command = Some(Action::Select(item));
                            }
                        }
                    });
                },
            );
            ui.separator();
            ui.vertical(|ui| {
                ScrollArea::both()
                    .id_salt(("form", selection))
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        self.pending |= ui.push_id(self.generation, |ui| self.form.show(ui)).inner;
                    });
            });
        });
    }
}

fn raw_editor(ui: &mut Ui, text: &mut String) -> bool {
    ScrollArea::both()
        .auto_shrink(false)
        .show(ui, |ui| {
            let font = egui::TextStyle::Monospace.resolve(ui.style());
            let color = ui.visuals().text_color();
            let mut layout = |ui: &Ui, buffer: &dyn egui::TextBuffer, _: f32| {
                ui.painter()
                    .layout_no_wrap(buffer.as_str().to_owned(), font.clone(), color)
            };
            let gutter = ui.cursor().min.x + 58.0;
            ui.horizontal_top(|ui| {
                ui.add_space(58.0);
                let output = TextEdit::multiline(text)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(24)
                    .layouter(&mut layout)
                    .show(ui);
                let clip = ui.clip_rect();
                let rows = &output.galley.rows;
                let top = output.galley_pos.y;
                let start = rows.partition_point(|row| row.rect().bottom() + top < clip.top());
                for (i, row) in rows.iter().enumerate().skip(start) {
                    let y = top + row.rect().top();
                    if y > clip.bottom() {
                        break;
                    }
                    ui.painter().text(
                        egui::pos2(gutter - 6.0, y),
                        egui::Align2::RIGHT_TOP,
                        i + 1,
                        font.clone(),
                        ui.visuals().weak_text_color(),
                    );
                }
                output.response.changed()
            })
            .inner
        })
        .inner
}

fn add_message(doc: &mut Document) -> Result<Selection> {
    let used: HashSet<_> = doc.messages.iter().map(Message::raw_id).collect();
    let id = (0x100..=0x7ff)
        .chain(0..0x100)
        .find(|id| !used.contains(id))
        .ok_or("All standard CAN IDs are in use.")?;
    let index = doc.messages.len();
    let name = (index + 1..)
        .map(|n| format!("Message{n}"))
        .find(|name| doc.messages.iter().all(|m| &m.name != name))
        .unwrap();
    doc.messages.push(Message {
        origin: None,
        id,
        extended: false,
        name,
        size: 8,
        transmitter: "Vector__XXX".into(),
        comment: String::new(),
        signals: vec![],
    });
    Ok(Selection::Message(index))
}

fn add_signal(doc: &mut Document, parent: usize) -> Result<Selection> {
    validate(doc)?;
    let message = &mut doc.messages[parent];
    let used: HashSet<_> = message.signals.iter().flat_map(Signal::bits).collect();
    let (start_bit, size) = (0..message.size * 8)
        .step_by(8)
        .find(|&start| (start..start + 8).all(|bit| !used.contains(&bit)))
        .map(|bit| (bit, 8))
        .or_else(|| {
            (0..message.size * 8)
                .find(|bit| !used.contains(bit))
                .map(|bit| (bit, 1))
        })
        .ok_or("The payload is full. Increase its length or edit an existing signal.")?;
    let index = message.signals.len();
    let name = (index + 1..)
        .map(|n| format!("Signal{n}"))
        .find(|name| message.signals.iter().all(|s| &s.name != name))
        .unwrap();
    message.signals.push(Signal {
        origin: None,
        name,
        start_bit,
        size,
        little_endian: true,
        signed: false,
        factor: 1.0,
        offset: 0.0,
        min: 0.0,
        max: if size == 8 { 255.0 } else { 1.0 },
        unit: String::new(),
        receivers: vec!["Vector__XXX".into()],
        multiplex: String::new(),
        value_type: "integer".into(),
        comment: String::new(),
        values: vec![],
    });
    Ok(Selection::Signal(parent, index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dbc_tool::ValueLabel;
    use crate::popup::testing::{button_pos, child_frame, pointer_input};
    use std::fs;

    #[test]
    fn probe_promotion_rejects_overlap_preserves_cancel_and_decodes_the_original_log() {
        use crate::{can_parser::CanParser, engine::Id, probe::Field, recording::reader::Capture};
        use std::sync::atomic::AtomicBool;
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("layout.dbc");
        let log = d.path().join("layout.log");
        fs::write(
            &log,
            "(0) can0 123#ABC0\n(1) can0 123#1230\n(2) can0 00000123#C0AB\n",
        )
        .unwrap();
        let mut editor = EditorState::default();
        let mut f = Field {
            start: 7,
            width: 12,
            little: false,
            signed: true,
            factor: 0.5,
            offset: -10.,
            unit: "kPa".into(),
            ..Default::default()
        };
        editor.propose(Id(291, false), 2, &f).unwrap();
        assert!(editor.unsaved && !path.exists());
        let before = editor.source.clone();
        f.name = "Overlap".into();
        assert!(
            editor
                .propose(Id(291, false), 2, &f)
                .unwrap_err()
                .contains("overlap")
        );
        assert_eq!(editor.source, before);
        editor.request(Action::Close);
        assert!(editor.confirmation.take().is_some());
        assert_eq!(editor.source, before);
        f.start = 4;
        f.little = true;
        f.name = "Intel".into();
        editor.propose(Id(291, true), 2, &f).unwrap();
        editor.save_to(&path).unwrap();
        let mut parser = CanParser::new();
        parser.open_dbc(path.display().to_string()).unwrap();
        let mut capture = Capture::open(&log, &AtomicBool::new(false)).unwrap();
        for (n, expected) in [-684., 135.5, -684.].into_iter().enumerate() {
            let row = capture.row(0, n as u64, &parser).unwrap();
            assert_eq!(row.samples[0].value, expected);
            assert_eq!(row.samples[0].unit, "kPa");
        }
        if let Some(python) = std::env::var_os("CYDERVIS_MUX_VERIFY_PYTHON") {
            assert!(
                std::process::Command::new(python)
                    .arg("tests/verify_probe.py")
                    .arg(path)
                    .arg(log)
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }

    #[test]
    fn create_edit_validate_and_round_trip_through_raw_source() {
        let mut editor = EditorState::default();
        assert!(!editor.is_dirty());
        editor.execute_inner(Action::AddMessage).unwrap();
        assert!(editor.is_dirty());
        let Form::Message { id, draft, .. } = &mut editor.form else {
            panic!()
        };
        *id = "0x321".into();
        draft.name = "EngineStatus".into();
        editor.pending = true;
        editor.execute_inner(Action::AddSignal).unwrap();
        assert_eq!(editor.document.messages[0].id, 801);
        let Form::Signal { draft, scaling, .. } = &mut editor.form else {
            panic!()
        };
        draft.name = "Speed".into();
        draft.unit = "km/h".into();
        draft.values.push(ValueLabel {
            value: "0".into(),
            label: "Stopped".into(),
        });
        scaling[0] = "0.5".into();
        editor.pending = true;
        editor.execute_inner(Action::ToggleMode).unwrap();
        assert!(editor.raw);
        assert!(editor.source.contains("BO_ 801 EngineStatus"));
        assert!(editor.source.contains("SG_ Speed"));
        assert!(editor.source.contains("(0.5,0)"));
        assert!(editor.source.contains("VAL_ 801 Speed 0 \"Stopped\";"));
        let original = std::mem::replace(&mut editor.source, "invalid dbc".into());
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("working.dbc");
        fs::write(&path, "keep this").unwrap();
        assert!(editor.save_to(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "keep this");
        assert!(editor.execute_inner(Action::ToggleMode).is_err());
        assert!(editor.raw);
        assert_eq!(editor.source, "invalid dbc");
        editor.source = original.replace("EngineStatus", "VehicleStatus");
        editor.execute_inner(Action::ToggleMode).unwrap();
        assert_eq!(editor.document.messages[0].name, "VehicleStatus");
        editor
            .execute_inner(Action::Select(Selection::Signal(0, 0)))
            .unwrap();
        let Form::Signal { scaling, .. } = &mut editor.form else {
            panic!()
        };
        scaling[0] = "NaN".into();
        editor.pending = true;
        let before = editor.source.clone();
        assert!(editor.execute_inner(Action::Apply).is_err());
        assert_eq!(editor.source, before);
        assert!(editor.pending);
        let Form::Signal { scaling, .. } = &mut editor.form else {
            panic!()
        };
        scaling[0] = "1".into();
        editor.execute_inner(Action::Validate).unwrap();
        assert!(editor.save_to(&path.with_extension("txt")).is_err());
        editor.save_to(&path).unwrap();
        assert!(!editor.is_dirty());
        assert_eq!(fs::read_to_string(&path).unwrap(), editor.source);
        assert!(editor.load(&tmp.path().join("missing.dbc")).is_err());
        assert_eq!(editor.path.as_deref(), Some(path.as_path()));
        editor.load(&path).unwrap();
        assert_eq!(editor.document.messages[0].signals[0].unit, "km/h");
    }

    #[test]
    fn invalid_ids_stay_in_the_form_and_revert_restores_the_file() {
        let mut editor = EditorState::default();
        editor.load(Path::new("tests/transmit.dbc")).unwrap();
        editor.select(Selection::Message(0));
        let original = editor.source.clone();
        for invalid in ["0x", "0xFFFFFFFFF", "0x+5", "-1", "A2", "0x20000000"] {
            let Form::Message { id, .. } = &mut editor.form else {
                panic!()
            };
            *id = invalid.into();
            editor.pending = true;
            assert!(
                editor
                    .execute_inner(Action::Select(Selection::Database))
                    .is_err()
            );
            assert_eq!(editor.form.selection(), Selection::Message(0));
            assert!(editor.is_dirty());
            assert_eq!(editor.source, original);
        }
        editor.execute_inner(Action::Revert).unwrap();
        assert!(!editor.is_dirty());
        let Form::Message { id, draft, .. } = &mut editor.form else {
            panic!()
        };
        assert_eq!(id, "0x10302");
        *id = "292".into();
        draft.extended = false;
        editor.pending = true;
        editor.execute_inner(Action::Apply).unwrap();
        assert!(editor.source.contains("SIG_VALTYPE_ 292 alpha : 1;"));
        editor.request(Action::Delete);
        assert!(editor.confirmation == Some(Action::Delete));
        assert_eq!(editor.document.messages.len(), 1);
        let action = editor.confirmation.take().unwrap();
        editor.execute_inner(action).unwrap();
        assert!(editor.document.messages.is_empty());
        assert!(!editor.source.contains("SIG_VALTYPE_"));
    }

    #[test]
    fn prompt_before_replacing_unsaved_work() {
        let mut editor = EditorState {
            visible: true,
            ..EditorState::default()
        };
        editor.execute_inner(Action::AddMessage).unwrap();
        for action in [Action::New, Action::Open, Action::Close] {
            editor.request(action);
            assert!(editor.confirmation.take() == Some(action));
            assert!(editor.visible && editor.is_dirty());
        }
        editor.execute(Action::Close);
        assert!(!editor.visible && !editor.is_dirty());
    }

    #[test]
    fn adds_free_bytes_around_motorola_signals_and_rejects_full_payload() {
        let mut document = parse("VERSION \"\"\nNS_ :\nBS_:\nBU_: ECU\nBO_ 256 Message1: 3 ECU\n SG_ RPM : 7|16@0+ (1,0) [0|9999] \"rpm\" ECU\n").unwrap();
        add_signal(&mut document, 0).unwrap();
        assert_eq!(document.messages[0].signals[1].start_bit, 16);
        assert!(add_signal(&mut document, 0).is_err());
        add_message(&mut document).unwrap();
        assert_eq!(document.messages[1].id, 257);
        validate(&document).unwrap();
    }

    #[test]
    fn opens_windows_1252_and_bom_and_saves_utf8() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("temperatures.dbc");
        let mut editor = EditorState::default();
        let code = b"VERSION \"32\xb0C\"\nNS_ :\nBS_:\nBU_: ECU\n";
        fs::write(&path, code).unwrap();
        editor.load(&path).unwrap();
        assert_eq!(editor.document.version, "32°C");
        editor.save_to(&path).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("32°C"));
        fs::write(&path, format!("\u{feff}{saved}")).unwrap();
        editor.load(&path).unwrap();
        assert_eq!(editor.source, saved);
    }

    fn frame(ctx: &Context, editor: &mut Editor, events: Vec<egui::Event>) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280., 800.),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| editor.show(ctx, false))
    }

    fn click(ctx: &Context, editor: &mut Editor, label: &str) {
        // Let egui measure the window, then use the actual button label as the target.
        frame(ctx, editor, vec![]);
        let output = frame(ctx, editor, vec![]);
        let pos = button_pos(&output, label);
        for pressed in [true, false] {
            frame(ctx, editor, pointer_input(pos, pressed));
        }
        frame(ctx, editor, vec![]);
    }

    #[test]
    fn egui_editor_navigates_forms_raw_mode_and_discard_dialog() {
        let ctx = Context::default();
        let mut editor = Editor::default();
        editor.open(&ctx);
        click(&ctx, &mut editor, "+ Message");
        assert_eq!(editor.state.lock().form.selection(), Selection::Message(0));
        click(&ctx, &mut editor, "+ Signal");
        assert_eq!(
            editor.state.lock().form.selection(),
            Selection::Signal(0, 0)
        );
        click(&ctx, &mut editor, "Raw DBC");
        assert!(editor.state.lock().raw);
        click(&ctx, &mut editor, "Decoded editor");
        assert!(!editor.state.lock().raw);
        click(&ctx, &mut editor, "New DBC");
        click(&ctx, &mut editor, "Cancel");
        assert!(editor.state.lock().confirmation.is_none());
        assert_eq!(editor.state.lock().document.messages.len(), 1);
        click(&ctx, &mut editor, "New DBC");
        click(&ctx, &mut editor, "Discard changes");
        assert!(!editor.is_dirty() && editor.state.lock().document.messages.is_empty());
    }

    #[test]
    fn native_editor_and_nested_confirmations_work_without_main_window_redraws() {
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        let mut editor = Editor::default();
        editor.open(&ctx);
        let root = frame(&ctx, &mut editor, vec![]);
        let editor_id = *root
            .viewport_output
            .keys()
            .find(|id| **id != egui::ViewportId::ROOT)
            .unwrap();
        let editor_frame = |events, closing| child_frame(&ctx, &root, editor_id, events, closing);
        let pos = button_pos(&editor_frame(vec![], false), "+ Message");
        editor_frame(pointer_input(pos, true), false);
        let edited = editor_frame(pointer_input(pos, false), false);
        assert!(editor.is_dirty());
        assert!(
            edited.viewport_output[&editor_id]
                .commands
                .iter()
                .any(|c| matches!(
                    c, egui::ViewportCommand::Title(title) if title.ends_with('*')
                ))
        );

        let close = editor_frame(vec![], true);
        assert!(
            close.viewport_output[&editor_id]
                .commands
                .contains(&egui::ViewportCommand::CancelClose)
        );
        let confirm_id = *close
            .viewport_output
            .iter()
            .find(|(_, child)| child.parent == editor_id)
            .unwrap()
            .0;
        assert!(editor.state.lock().confirmation == Some(Action::Close));
        // Interacting with the editor behind the confirmation cannot change its contents.
        for pressed in [true, false] {
            editor_frame(pointer_input(pos, pressed), false);
        }
        assert_eq!(editor.state.lock().document.messages.len(), 1);
        // The confirmation owns its own close event. Rejecting it leaves the edit intact.
        child_frame(&ctx, &close, confirm_id, vec![], true);
        editor_frame(vec![], false);
        assert!(editor.state.lock().confirmation.is_none());
        assert!(editor.is_dirty());

        let pos = button_pos(&editor_frame(vec![], false), "Delete");
        editor_frame(pointer_input(pos, true), false);
        let delete = editor_frame(pointer_input(pos, false), false);
        let prompt = child_frame(&ctx, &delete, confirm_id, vec![], false);
        let pos = button_pos(&prompt, "Delete");
        for pressed in [true, false] {
            child_frame(
                &ctx,
                &delete,
                confirm_id,
                pointer_input(pos, pressed),
                false,
            );
        }
        editor_frame(vec![], false);
        assert!(editor.state.lock().confirmation.is_none());
        assert!(editor.state.lock().document.messages.is_empty());

        let close = editor_frame(vec![], true);
        let prompt = child_frame(&ctx, &close, confirm_id, vec![], false);
        let pos = button_pos(&prompt, "Discard changes");
        for pressed in [true, false] {
            child_frame(&ctx, &close, confirm_id, pointer_input(pos, pressed), false);
        }
        editor_frame(vec![], false);
        assert!(!editor.state.lock().visible);
        assert!(!editor.is_dirty());
    }
}
