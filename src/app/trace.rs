use crate::{
    can_parser::CanParser,
    engine::{Engine, Id},
    frame::CanFrame,
    history::{Entry, MAX_LIMIT, Rows},
    timestamps::{Origin, format_seconds},
};
use egui::{RichText, ScrollArea, TextEdit, Ui};
use std::{fmt::Write, sync::Arc};

pub(super) fn decoded(frame: &CanFrame, parser: &CanParser) -> String {
    let mut text = String::new();
    if let Some(active) = parser.signals(frame) {
        if let Some(warning) = active.branch.warning() {
            text.push_str(warning);
        }
        for (_, s) in active.iter() {
            let _ = write!(
                text,
                "  {} → {} {}",
                s.name,
                parser.formatted(active.message, s, frame.data()),
                s.unit
            );
        }
    }
    text
}

fn raw(entry: &Entry, origin: Origin) -> String {
    format!(
        "{}  {}  {}",
        entry.bus,
        entry.meta.label(),
        crate::format_can_frame(entry, origin).trim_end()
    )
}

#[derive(Default)]
struct Query {
    id: Option<u32>,
    bytes: Vec<u8>,
}
impl Query {
    fn parse(id: &str, data: &str) -> Option<Self> {
        let id = id.trim().trim_start_matches("0x");
        let id = if id.is_empty() {
            None
        } else {
            Some(
                u32::from_str_radix(id, 16)
                    .ok()
                    .filter(|n| *n <= 0x1fff_ffff)?,
            )
        };
        let data: String = data.chars().filter(|c| !c.is_whitespace()).collect();
        if !data.len().is_multiple_of(2) || data.len() > 128 || !data.is_ascii() {
            return None;
        }
        let bytes = (0..data.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&data[i..i + 2], 16).ok())
            .collect::<Option<Vec<_>>>()?;
        Some(Self { id, bytes })
    }
    fn matches(&self, e: &Entry) -> bool {
        self.id.is_none_or(|id| e.id() == id)
            && (self.bytes.is_empty()
                || e.data().windows(self.bytes.len()).any(|w| w == self.bytes))
    }
}

#[derive(Default)]
pub(super) struct Table {
    pub(super) probe: Option<crate::probe::Input>,
    pub(super) selected: Option<u64>,
    pub(super) follow: bool,
    pub(super) id: String,
    pub(super) data: String,
    bookmarks: Vec<u64>,
    pub(super) pinned: Option<Arc<Entry>>,
    notice: String,
    jump: bool,
    was_paused: bool,
}

impl Table {
    pub fn new() -> Self {
        Self {
            follow: true,
            ..Default::default()
        }
    }
    pub(super) fn select(&mut self, n: u64, jump: bool) {
        self.selected = Some(n);
        self.follow = false;
        self.jump = jump;
        self.notice.clear();
    }
    fn search(&mut self, rows: &Rows, forward: bool) {
        let Some(query) = Query::parse(&self.id, &self.data) else {
            self.notice = "Enter a hex ID and whole hex bytes such as 0A FF.".into();
            return;
        };
        let pivot = self
            .selected
            .and_then(|n| rows.binary_search_by_key(&n, |e| e.number).ok());
        let len = rows.len();
        for step in 0..len {
            let i = if forward {
                (pivot.map_or(0, |i| i + 1) + step) % len
            } else {
                (pivot.unwrap_or(len) + len - 1 - step) % len
            };
            if query.matches(&rows[i]) {
                self.select(rows[i].number, true);
                return;
            }
        }
        self.notice = "No matches in retained history.".into();
    }

    pub fn ui(&mut self, ui: &mut Ui, engine: &mut Engine) {
        if self.was_paused && !engine.display_paused {
            self.follow = true;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if engine.display_paused {
                    "Resume view"
                } else {
                    "Pause view"
                })
                .clicked()
            {
                engine.display_paused = !engine.display_paused;
                self.follow = !engine.display_paused;
            }
            ui.checkbox(&mut self.follow, "Follow");
            ui.label("Capacity");
            let mut limit = engine.history_limit;
            if ui
                .add_enabled(
                    !engine.display_paused,
                    egui::DragValue::new(&mut limit).range(1..=MAX_LIMIT),
                )
                .changed()
            {
                engine.resize_history(limit);
            }
            let rows = &engine.history;
            let span = rows
                .front()
                .and_then(|e| e.timestamp())
                .zip(rows.back().and_then(|e| e.timestamp()))
                .map_or(0., |(a, b)| (b as f64 - a as f64) / 1e6);
            ui.label(format!("{} frames · {span:.6} s", rows.len()));
            ui.weak("Δ from previous row · changed bytes in yellow");
        });
        self.was_paused = engine.display_paused;
        let rows = &engine.history;
        let origin = engine.timeline.origin();
        if self.follow {
            self.selected = rows.back().map(|e| e.number);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Find");
            ui.add(
                TextEdit::singleline(&mut self.id)
                    .hint_text("ID (hex)")
                    .desired_width(94.),
            );
            ui.add(
                TextEdit::singleline(&mut self.data)
                    .hint_text("Payload bytes")
                    .desired_width(156.),
            );
            if ui.button("Previous").clicked() {
                self.search(rows, false);
            }
            if ui.button("Next").clicked() {
                self.search(rows, true);
            }
            if !self.bookmarks.is_empty() {
                egui::ComboBox::from_id_salt("trace bookmarks")
                    .selected_text("Bookmarks")
                    .show_ui(ui, |ui| {
                        for i in 0..self.bookmarks.len() {
                            let n = self.bookmarks[i];
                            if ui.selectable_label(false, format!("Go to #{n}")).clicked() {
                                self.select(n, true);
                            }
                        }
                    });
                if ui.button("Clear bookmarks").clicked() {
                    self.bookmarks.clear();
                }
            }
        });
        let index = self
            .selected
            .and_then(|n| rows.binary_search_by_key(&n, |e| e.number).ok());
        if let Some(i) = index {
            let e = &rows[i];
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("#{}", e.number));
                if ui.button("Inspect bits…").clicked() {
                    match crate::probe::Input::live(e, engine.generation) {
                        Ok(input) => self.probe = Some(input),
                        Err(e) => self.notice = e,
                    }
                }
                if ui.button("Copy raw").clicked() {
                    ui.ctx().copy_text(raw(e, origin));
                }
                if ui.button("Pin frame").clicked() {
                    self.pinned = Some(e.clone());
                }
                if let Some(b) = self.bookmarks.iter().position(|n| *n == e.number) {
                    if ui.button("Remove bookmark").clicked() {
                        self.bookmarks.remove(b);
                    }
                } else if ui.button("Bookmark").clicked() {
                    if self.bookmarks.len() < 64 {
                        self.bookmarks.push(e.number);
                    } else {
                        self.notice = "64 bookmarks saved. Remove one to add another.".into();
                    }
                }
                let details = decoded(e, &engine.parser);
                if !details.is_empty() {
                    ui.add(egui::Label::new(&details).truncate())
                        .on_hover_text(details);
                }
            });
        } else if let Some(n) = self.selected {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("#{n} expired or was removed by a filter or display reset."),
            );
        }
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        if let Some(e) = self.pinned.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Pinned #{}", e.number));
                let text = raw(&e, origin);
                if ui.button("Copy pin").clicked() {
                    ui.ctx().copy_text(text.clone());
                }
                if ui.button("Unpin").clicked() {
                    self.pinned = None;
                }
                ui.monospace(text);
            });
        }
        if rows.is_empty() {
            ui.weak("No frames match the current trace.");
            return;
        }
        let height = ui.spacing().interact_size.y;
        let stride = height + ui.spacing().item_spacing.y;
        let view = ui.available_height().max(40.);
        let mut area = ScrollArea::both()
            .id_salt("trace rows")
            .auto_shrink([false, false])
            .max_height(view);
        if self.follow || self.jump {
            if let Some(i) = index {
                area = area.vertical_scroll_offset(if self.follow {
                    (rows.len() as f32 * stride - view).max(0.)
                } else {
                    (i as f32 * stride - view * 0.4)
                        .clamp(0., (rows.len() as f32 * stride - view).max(0.))
                });
            }
            self.jump = false;
        }
        area.show_rows(ui, height, rows.len(), |ui, range| {
            for i in range {
                let e = &rows[i];
                let us = e.timestamp().unwrap_or_default();
                let dt = i
                    .checked_sub(1)
                    .and_then(|j| rows[j].timestamp())
                    .map_or_else(
                        || "—".into(),
                        |p| format!("{:+}", i128::from(us) - i128::from(p)),
                    );
                let kind = if e.is_error() {
                    "ERR"
                } else if e.is_rtr() {
                    "RTR"
                } else if e.is_extended() {
                    "EXT"
                } else {
                    "STD"
                };
                ui.horizontal(|ui| {
                    let line = format!(
                        "{:>7}  {:>14} s  Δ {:>9} µs  {:>6}  {kind} {:>10} [{:2}]",
                        e.number,
                        format_seconds(origin.timestamp_us(us)),
                        dt,
                        e.bus,
                        Id::of(e).text(true),
                        e.dlc()
                    );
                    if ui
                        .selectable_label(index == Some(i), RichText::new(line).monospace())
                        .clicked()
                    {
                        self.select(e.number, false);
                    }
                    if let Some(label) = e.fd_label() {
                        ui.monospace(label);
                    }
                    for (b, byte) in e.data().iter().enumerate() {
                        let mut label = RichText::new(format!("{byte:02X}")).monospace();
                        if e.changed & (1 << b) != 0 {
                            label = label.color(egui::Color32::YELLOW);
                        }
                        if ui
                            .add(egui::Label::new(label).sense(egui::Sense::click()))
                            .clicked()
                        {
                            self.select(e.number, false);
                        }
                    }
                    ui.label(e.meta.label());
                });
            }
        });
    }
}
