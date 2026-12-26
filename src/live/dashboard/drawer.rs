//! Named sheets keep independent chart and scroll state. All sheets use the
//! same live signal history, including sheets that are currently out of view.
use super::*;
use egui::{Button, CursorIcon, ScrollArea, Sense, Stroke, TextEdit};

const MAX_SHEETS: usize = 32;

#[derive(Clone, Copy)]
enum Action {
    New,
    Duplicate,
    Rename,
    Delete,
}

pub(in crate::live) struct Deck {
    pub(in crate::live) items: Vec<Dashboard>,
    pub(in crate::live) active: usize,
    open: bool,
    action: Option<Action>,
    draft: String,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            items: vec![Dashboard::default()],
            active: 0,
            open: false,
            action: None,
            draft: String::new(),
        }
    }
}

impl Deck {
    pub(in crate::live) fn restore(
        first: Option<Sheet>,
        more: Vec<Sheet>,
        active: usize,
    ) -> Result<Self, String> {
        if more.len() >= MAX_SHEETS || active > more.len() || (first.is_none() && !more.is_empty())
        {
            return Err("Invalid dashboard list or active dashboard.".into());
        }
        let mut names = std::collections::HashSet::new();
        let mut items = Vec::new();
        for sheet in std::iter::once(first.unwrap_or_default()).chain(more) {
            sheet.validate()?;
            if !names.insert(sheet.name.trim().to_lowercase()) {
                return Err("Dashboard names must be unique.".into());
            }
            items.push(Dashboard {
                sheet,
                offset: Some(Vec2::ZERO),
                ..Default::default()
            });
        }
        Ok(Self {
            items,
            active,
            ..Self::default()
        })
    }

    pub(in crate::live) fn current(&self) -> &Dashboard {
        &self.items[self.active]
    }
    pub(in crate::live) fn current_mut(&mut self) -> &mut Dashboard {
        &mut self.items[self.active]
    }
    pub(in crate::live) fn drop_signals(&mut self) {
        for item in &mut self.items {
            item.drop_signals();
        }
    }
    pub(in crate::live) fn reset_charts(&mut self) {
        for item in &mut self.items {
            item.reset_charts();
        }
    }
    fn select(&mut self, index: usize) {
        self.active = index;
        let board = self.current_mut();
        board.offset = Some(board.viewport.map_or(Vec2::ZERO, |rect| rect.min.to_vec2()));
        board.editing = None;
        board.picker = None;
        board.grab = None;
        self.open = false;
        self.action = None;
    }
    fn can_use(&self, name: &str) -> bool {
        let name = name.trim().to_lowercase();
        !name.is_empty()
            && name.chars().count() <= 64
            && !name.chars().any(char::is_control)
            && self
                .items
                .iter()
                .all(|b| b.sheet.name.trim().to_lowercase() != name)
    }
    fn begin(&mut self, action: Action) {
        self.action = Some(action);
        self.draft = match action {
            Action::Delete | Action::Rename => self.current().sheet.name.clone(),
            _ => (1..)
                .map(|i| format!("Dashboard {i}"))
                .find(|name| self.can_use(name))
                .unwrap(),
        };
    }
    fn confirm(&mut self, action: Action) {
        let name = self.draft.trim().to_owned();
        match action {
            Action::New | Action::Duplicate => {
                let mut sheet = if matches!(action, Action::Duplicate) {
                    self.current().sheet.clone()
                } else {
                    Sheet::default()
                };
                sheet.name = name;
                self.items.push(Dashboard {
                    sheet,
                    ..Default::default()
                });
                self.active = self.items.len() - 1;
            }
            Action::Rename => self.current_mut().sheet.name = name,
            Action::Delete => {
                self.items.remove(self.active);
                self.active = self.active.min(self.items.len() - 1);
            }
        }
        self.select(self.active);
    }

    pub(super) fn menu_button(&mut self, ui: &mut Ui) {
        let name = &self.current().sheet.name;
        let width = ui.fonts(|fonts| {
            fonts
                .layout_no_wrap(
                    name.clone(),
                    egui::FontId::proportional(14.),
                    Color32::WHITE,
                )
                .size()
                .x
        });
        let (rect, response) =
            ui.allocate_exact_size(vec2((width + 43.).min(176.), 25.), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Dashboards")
        });
        let visuals = ui.style().interact_selectable(&response, self.open);
        ui.painter().rect_filled(rect, 4, visuals.bg_fill);
        let c = rect.left_center() + vec2(15., 0.);
        for dy in [-4., 0., 4.] {
            ui.painter().hline(
                c.x - 6.0..=c.x + 6.0,
                c.y + dy,
                Stroke::new(1.6_f32, ACCENT),
            );
        }
        let mut text = egui::text::LayoutJob::simple_singleline(
            name.clone(),
            egui::FontId::proportional(14.),
            visuals.text_color(),
        );
        text.wrap.max_width = rect.width() - 36.;
        text.wrap.max_rows = 1;
        text.wrap.break_anywhere = true;
        let galley = ui.fonts(|f| f.layout_job(text));
        ui.painter().galley(
            rect.left_center() + vec2(29., -galley.size().y / 2.),
            galley,
            visuals.text_color(),
        );
        if response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(format!("Dashboards · {name}"))
            .clicked()
        {
            self.open = !self.open;
            self.action = None;
            let board = self.current_mut();
            board.editing = None;
            board.picker = None;
        }
    }

    pub(super) fn drawer(&mut self, ui: &mut Ui) -> bool {
        if !self.open {
            return false;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.open = false;
            return false;
        }
        let mut changed = false;
        egui::SidePanel::left(ui.id().with("dashboard drawer"))
            .resizable(false)
            .exact_width(236.)
            .show_inside(ui, |ui| {
                ui.set_min_width(212.);
                ScrollArea::vertical()
                    .id_salt("dashboard list")
                    .show(ui, |ui| {
                        ui.add_space(7.);
                        ui.horizontal(|ui| {
                            ui.heading("Dashboards");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("X").on_hover_text("Close drawer").clicked()
                                    {
                                        self.open = false;
                                    }
                                },
                            );
                        });
                        ui.add_space(6.);
                        if let Some(action) = self.action {
                            let title = match action {
                                Action::New => "New dashboard",
                                Action::Duplicate => "Duplicate dashboard",
                                Action::Rename => "Rename dashboard",
                                Action::Delete => "Delete dashboard",
                            };
                            ui.label(RichText::new(title).strong());
                            let delete = matches!(action, Action::Delete);
                            let mut enter = false;
                            if delete {
                                ui.label(format!("Remove “{}” and all its widgets?", self.draft));
                            } else {
                                let input = ui.add(
                                    TextEdit::singleline(&mut self.draft)
                                        .char_limit(64)
                                        .hint_text("Dashboard name"),
                                );
                                enter = input.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            }
                            let valid = delete || self.can_use(&self.draft);
                            if !valid {
                                ui.weak("Choose a unique name.");
                            }
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(
                                        valid,
                                        Button::new(if delete { "Delete" } else { "Save" }),
                                    )
                                    .clicked()
                                    || (enter && valid)
                                {
                                    self.confirm(action);
                                    changed = true;
                                }
                                if ui.button("Cancel").clicked() {
                                    self.action = None;
                                }
                            });
                            ui.separator();
                        } else {
                            if ui
                                .add_enabled(
                                    self.items.len() < MAX_SHEETS,
                                    Button::new("+ New dashboard"),
                                )
                                .clicked()
                            {
                                self.begin(Action::New);
                            }
                            ui.add_space(6.);
                        }
                        for index in 0..self.items.len() {
                            let sheet = &self.items[index].sheet;
                            let button =
                                Button::selectable(index == self.active, &sheet.name).truncate();
                            if ui
                                .add_sized([ui.available_width(), 30.], button)
                                .on_hover_text(format!(
                                    "{} · {} widgets",
                                    sheet.name,
                                    sheet.widgets.len()
                                ))
                                .clicked()
                            {
                                self.select(index);
                                changed = true;
                                break;
                            }
                        }
                        if self.action.is_none() {
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Rename").clicked() {
                                    self.begin(Action::Rename);
                                }
                                if ui
                                    .add_enabled(
                                        self.items.len() < MAX_SHEETS,
                                        Button::new("Duplicate"),
                                    )
                                    .clicked()
                                {
                                    self.begin(Action::Duplicate);
                                }
                                if ui
                                    .add_enabled(self.items.len() > 1, Button::new("Delete"))
                                    .clicked()
                                {
                                    self.begin(Action::Delete);
                                }
                            });
                        }
                    });
            });
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::CanFrame;

    #[test]
    fn hidden_signals_keep_updating_and_duplicate_sheets_reuse_history() {
        let mut engine = Engine::new().unwrap();
        engine.load_dbc(Some("tests/timeline.dbc".into())).unwrap();
        let mut live = Live::default();
        live.update(&mut engine);
        live.toggle(&mut engine, Id(291, false), "Voltage".into());
        live.boards.begin(Action::New);
        live.boards.confirm(Action::New);
        live.sync_series(&mut engine).unwrap();
        assert_eq!(live.series.len(), 1);
        assert!(live.series[0].active_color.is_none());
        let mut frame = CanFrame::new(291, &[0x80, 0xbb, 0, 0, 0, 0, 0, 0]).unwrap();
        frame.set_timestamp(Some(41_000));
        engine.plot_frames.push_back(frame);
        live.update(&mut engine);
        live.boards.select(0);
        live.boards.begin(Action::Duplicate);
        live.boards.confirm(Action::Duplicate);
        live.sync_series(&mut engine).unwrap();
        assert!(live.series[0].active_color.is_some());
        assert_eq!(live.series.len(), 1);
        assert_eq!(live.series[0].latest, Some(48.));
        live.boards.begin(Action::Rename);
        assert!(!live.boards.can_use("dashboard 1"));
        live.boards.draft = "Volts".into();
        live.boards.confirm(Action::Rename);
        assert_eq!(live.boards.current().sheet.name, "Volts");
        let sheet = live.boards.current().sheet.clone();
        assert!(Deck::restore(Some(sheet.clone()), vec![sheet], 1).is_err());
    }
}
