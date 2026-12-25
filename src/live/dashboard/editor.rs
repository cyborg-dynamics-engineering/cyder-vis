use super::*;
use egui::{Align2, Button, DragValue, ScrollArea, TextEdit, Window};

enum Target {
    Add,
    Stack(usize),
    Overlay(usize, usize),
    Replace(usize, usize, usize),
}

pub(super) struct Picker {
    target: Target,
    kind: Kind,
    search: String,
}
impl Default for Picker {
    fn default() -> Self {
        Self {
            target: Target::Add,
            kind: Kind::Chart,
            search: String::new(),
        }
    }
}

fn kind_picker(ui: &mut Ui, kind: &mut Kind) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        for k in Kind::DATA {
            ui.selectable_value(kind, k, k.name());
        }
    });
}

impl Picker {
    fn show(&mut self, ui: &mut Ui, engine: &Engine) -> Option<Source> {
        let mut chosen = None;
        ui.set_width(358.);
        match self.target {
            Target::Add => kind_picker(ui, &mut self.kind),
            Target::Stack(_) => {
                ui.weak("New row with its own Y axis and the same time axis.");
            }
            Target::Overlay(..) => {
                ui.weak("Overlay on this row using the same Y axis.");
            }
            Target::Replace(..) => {
                ui.weak("Choose a replacement signal.");
            }
        }
        let Some(dbc) = engine.parser.dbc() else {
            ui.label("Load a database on the DBC tab to add live signals.");
            return None;
        };
        ui.add(
            TextEdit::singleline(&mut self.search)
                .hint_text("Find a message, signal or CAN ID")
                .desired_width(f32::INFINITY),
        );
        let search = self.search.to_lowercase();
        let mut matches = vec![];
        for m in &dbc.messages {
            let raw = m.id.raw();
            let id = Id(raw & 0x1fff_ffff, raw & (1 << 31) != 0);
            let msg = search.is_empty()
                || m.name.to_lowercase().contains(&search)
                || id.text(true).to_lowercase().contains(&search);
            for sig in &m.signals {
                if msg || sig.name.to_lowercase().contains(&search) {
                    matches.push((id, &m.name, sig));
                }
            }
        }
        if matches.is_empty() {
            ui.weak("No matching signals");
        }
        ScrollArea::vertical()
            .max_height(330.)
            .show_rows(ui, 25., matches.len(), |ui, range| {
                for idx in range {
                    let (id, message, sig) = matches[idx];
                    let label =
                        format!("{}   {}.{}  {}", id.text(true), message, sig.name, sig.unit);
                    if ui
                        .add_sized([ui.available_width(), 25.], Button::new(&label).truncate())
                        .on_hover_text(&label)
                        .clicked()
                    {
                        chosen = Some((id, sig.name.clone()));
                    }
                }
            });
        chosen
    }
}

fn bounds(ui: &mut Ui, values: &mut [f64; 2]) {
    ui.horizontal(|ui| {
        let before = *values;
        let speed = ((values[1] - values[0]) / 200.).clamp(0.001, 100.);
        for (label, v) in ["Min", "Max"].into_iter().zip(values.iter_mut()) {
            ui.label(label);
            ui.add(DragValue::new(v).speed(speed));
        }
        if values[0] >= values[1] || !(values[1] - values[0]).is_finite() {
            *values = before;
        }
    });
}

#[derive(Default)]
enum Action {
    #[default]
    None,
    Done,
    Remove,
    Duplicate,
    Pick(Target),
    DeleteLine(usize, usize),
    Move(usize, usize, Option<usize>),
}

impl Widget {
    fn editor(&mut self, ui: &mut Ui, i: usize) -> Action {
        let mut action = Action::None;
        ui.set_width(362.);
        let text = self.kind == Kind::Text;
        if text {
            ui.label("Text");
            ui.add(
                TextEdit::multiline(&mut self.label)
                    .desired_width(f32::INFINITY)
                    .char_limit(1024)
                    .desired_rows(3),
            );
            ui.horizontal(|ui| {
                ui.label("Size");
                ui.add(
                    DragValue::new(&mut self.text_size)
                        .range(10. ..=96.)
                        .suffix(" px"),
                );
                ui.label("Color");
                ui.color_edit_button_srgb(&mut self.color);
            });
        } else {
            if self.lines().count() == 1 {
                let mut kind = self.kind;
                kind_picker(ui, &mut kind);
                if kind != self.kind {
                    self.set_kind(kind);
                    self.chart = Default::default();
                }
            }
            ui.horizontal(|ui| {
                ui.label("Label");
                ui.add(
                    TextEdit::singleline(&mut self.label)
                        .desired_width(f32::INFINITY)
                        .char_limit(1024),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Background");
                ui.color_edit_button_srgb(&mut self.background);
                ui.label("Decimals");
                ui.add(DragValue::new(&mut self.decimals).range(0..=6));
            });
            if matches!(self.kind, Kind::Gauge | Kind::Bar) {
                bounds(ui, &mut self.range);
            }
            if self.kind == Kind::Indicator {
                ui.horizontal(|ui| {
                    ui.label("On at or above");
                    ui.add(DragValue::new(&mut self.threshold).speed(0.1));
                });
            }
            let chart = self.kind == Kind::Chart;
            if chart {
                ui.horizontal(|ui| {
                    ui.label("Time span");
                    let mut seconds = self.span_us as f64 / 1e6;
                    if ui
                        .add(
                            DragValue::new(&mut seconds)
                                .range(0.01..=30.)
                                .speed(0.01)
                                .suffix(" s"),
                        )
                        .changed()
                    {
                        self.span_us = (seconds * 1e6).round() as i64;
                    }
                    ui.weak("Shared by all rows");
                });
            }
            let count = self.lines().count();
            let rows = self.rows.len();
            let lengths = self.rows.iter().map(|r| r.lines.len()).collect::<Vec<_>>();
            for (r, row) in self.rows.iter_mut().enumerate() {
                ui.push_id(r, |ui| {
                    ui.separator();
                    if chart {
                        ui.horizontal(|ui| {
                            ui.strong(format!("Row {}", r + 1));
                            let mut auto = row.bounds.is_none();
                            if ui.checkbox(&mut auto, "Auto Y").changed() {
                                row.bounds = (!auto).then_some(self.range);
                            }
                            if ui
                                .add_enabled(row.lines.len() < 16, Button::new("+ Overlay"))
                                .on_hover_text("Add a signal sharing this Y axis")
                                .clicked()
                            {
                                action = Action::Pick(Target::Overlay(i, r));
                            }
                        });
                        if let Some(range) = &mut row.bounds {
                            bounds(ui, range);
                        }
                    }
                    for (j, line) in row.lines.iter_mut().enumerate() {
                        ui.push_id(j, |ui| {
                            ui.horizontal(|ui| {
                                ui.color_edit_button_srgb(&mut line.color);
                                let source =
                                    format!("{}  {}", line.source.0.text(true), line.source.1);
                                if ui
                                    .add_sized([185., 24.], Button::new(&source).truncate())
                                    .on_hover_text(format!("{source} · Change signal"))
                                    .clicked()
                                {
                                    action = Action::Pick(Target::Replace(i, r, j));
                                }
                                if count > 1 {
                                    ui.menu_button("Move", |ui| {
                                        for (k, len) in lengths.iter().enumerate() {
                                            if k != r
                                                && *len < 16
                                                && ui
                                                    .button(format!("Overlay on row {}", k + 1))
                                                    .clicked()
                                            {
                                                action = Action::Move(r, j, Some(k));
                                                ui.close();
                                            }
                                        }
                                        if lengths[r] > 1
                                            && rows < 32
                                            && ui.button("New row").clicked()
                                        {
                                            action = Action::Move(r, j, None);
                                            ui.close();
                                        }
                                    });
                                    if ui
                                        .small_button("×")
                                        .on_hover_text("Remove signal")
                                        .clicked()
                                    {
                                        action = Action::DeleteLine(r, j);
                                    }
                                }
                            });
                            if chart {
                                ui.horizontal(|ui| {
                                    ui.label("Legend");
                                    ui.add(
                                        TextEdit::singleline(&mut line.label)
                                            .desired_width(f32::INFINITY)
                                            .char_limit(128),
                                    );
                                });
                            }
                        });
                    }
                });
            }
            if chart
                && ui
                    .add_enabled(rows < 32, Button::new("+ Stacked row"))
                    .on_hover_text("Add a row with a separate Y axis")
                    .clicked()
            {
                action = Action::Pick(Target::Stack(i));
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Duplicate").clicked() {
                action = Action::Duplicate;
            }
            if ui
                .button(RichText::new("Remove").color(ui.visuals().error_fg_color))
                .clicked()
            {
                action = Action::Remove;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Done").clicked() {
                    action = Action::Done;
                }
            });
        });
        action
    }
}

impl Dashboard {
    pub(super) fn remove(&mut self, i: usize) {
        self.sheet.widgets.remove(i);
        self.editing = None;
        self.grab = None;
        self.picker = None;
        self.reveal = None;
    }

    fn insert(&mut self, picker: Picker, source: Source, engine: &Engine) -> Result<(), String> {
        let info = signal(engine, &source)?;
        if !matches!(picker.target, Target::Replace(..))
            && self.sheet.widgets.iter().flat_map(Widget::lines).count() >= LIMIT
        {
            return Err("Dashboard signal limit reached.".into());
        }
        let i = match picker.target {
            Target::Add => {
                let name = source.1.clone();
                self.add(picker.kind, Some(source), info.range, name)?;
                return Ok(());
            }
            Target::Stack(i) | Target::Overlay(i, _) | Target::Replace(i, ..) => i,
        };
        let w = &mut self.sheet.widgets[i];
        let line = Line {
            label: source.1.chars().take(128).collect(),
            source,
            color: bytes(COLORS[w.lines().count() % COLORS.len()]),
        };
        match picker.target {
            Target::Replace(_, r, j) => {
                let old = &mut w.rows[r].lines[j];
                if w.label == old.source.1 {
                    w.label.clone_from(&line.label);
                }
                if old.label == old.source.1 {
                    old.label.clone_from(&line.label);
                }
                old.source = line.source;
                if w.kind != Kind::Chart {
                    w.range = info.range;
                }
            }
            Target::Overlay(_, r) => w.rows[r].lines.push(line),
            Target::Stack(_) => w.rows.push(Row {
                lines: vec![line],
                bounds: None,
            }),
            Target::Add => unreachable!(),
        }
        w.chart = Default::default();
        w.set_kind(w.kind);
        Ok(())
    }

    pub(super) fn windows(&mut self, ui: &mut Ui, engine: &Engine) -> Result<bool, String> {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.picker.take().is_none() {
                self.editing = None;
            }
            return Ok(false);
        }
        if let Some(picker) = &mut self.picker {
            let mut open = true;
            let choice = Window::new("Choose signal")
                .id(ui.id().with("dashboard picker"))
                .default_pos(ui.clip_rect().min + vec2(40., 36.))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ui.ctx(), |ui| picker.show(ui, engine))
                .and_then(|r| r.inner.flatten());
            if let Some(src) = choice {
                let picker = self.picker.take().unwrap();
                self.insert(picker, src, engine)?;
                return Ok(true);
            }
            if !open {
                self.picker = None;
            }
        } else if let Some(i) = self.editing {
            let mut open = true;
            let w = &mut self.sheet.widgets[i];
            let before = w.lines().map(|l| l.color).collect::<Vec<_>>();
            let action = Window::new("Edit widget")
                .id(ui.id().with("widget inspector"))
                .default_pos(Align2::RIGHT_TOP.pos_in_rect(&ui.clip_rect()) - vec2(372., -40.))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ui.ctx(), |ui| {
                    ScrollArea::vertical()
                        .max_height((ui.ctx().screen_rect().height() - 110.).max(150.))
                        .show(ui, |ui| w.editor(ui, i))
                        .inner
                })
                .and_then(|r| r.inner)
                .unwrap_or_default();
            if !open {
                self.editing = None;
            }
            match action {
                Action::Remove => {
                    self.remove(i);
                    return Ok(true);
                }
                Action::Done => self.editing = None,
                Action::Duplicate => {
                    let mut copy = w.clone();
                    copy.chart = Default::default();
                    self.editing = Some(self.place(copy)?);
                    return Ok(true);
                }
                Action::Pick(target) => {
                    self.picker = Some(Picker {
                        target,
                        ..Default::default()
                    })
                }
                Action::Move(r, j, _) | Action::DeleteLine(r, j) => {
                    let line = w.rows[r].lines.remove(j);
                    if let Action::Move(_, _, target) = action {
                        if let Some(k) = target {
                            w.rows[k].lines.push(line);
                        } else {
                            w.rows.push(Row {
                                lines: vec![line],
                                bounds: None,
                            });
                        }
                    }
                    w.rows.retain(|row| !row.lines.is_empty());
                    w.chart = Default::default();
                    w.set_kind(w.kind);
                    return Ok(true);
                }
                Action::None => return Ok(w.lines().map(|l| l.color).ne(before)),
            }
        }
        Ok(false)
    }
}
