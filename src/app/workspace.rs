//! A single tab row, optionally divided into two stacked groups.
use super::*;
use egui::{Align, Align2, CursorIcon, FontId, Layout, Rect, Sense, StrokeKind, UiBuilder, pos2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) enum Tab {
    Interface,
    Receive,
    Timing,
    #[serde(alias = "Plot")]
    Dashboard,
    Transmit,
    Dbc,
    Trace,
}

const TABS: [Tab; 7] = [
    Tab::Interface,
    Tab::Dashboard,
    Tab::Receive,
    Tab::Timing,
    Tab::Transmit,
    Tab::Dbc,
    Tab::Trace,
];

impl Tab {
    fn name(self) -> &'static str {
        match self {
            Self::Interface => "Interface",
            Self::Receive => "Receive",
            Self::Timing => "Timing",
            Self::Dashboard => "Dashboard",
            Self::Transmit => "Transmit",
            Self::Dbc => "DBC",
            Self::Trace => "Trace",
        }
    }
}

// The upper group is the complement of the lower one. A tab can never be
// duplicated, and adding a new tab to the application also updates old projects.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Split {
    pub tabs: Vec<Tab>,
    pub active: Tab,
}

pub(super) fn validate(top: Tab, split: Option<&Split>) -> Result<(), String> {
    if split.is_some_and(|s| {
        !s.tabs.contains(&s.active)
            || s.tabs.contains(&top)
            || s.tabs
                .iter()
                .enumerate()
                .any(|(i, t)| s.tabs[..i].contains(t))
    }) {
        return Err("Invalid tab groups in project.".into());
    }
    Ok(())
}

impl App {
    pub(super) fn visible(&self, tab: Tab) -> bool {
        self.tab == tab || self.project.split.as_ref().is_some_and(|s| s.active == tab)
    }

    pub(super) fn activate(&mut self, tab: Tab) {
        if let Some(split) = &mut self.project.split
            && split.tabs.contains(&tab)
        {
            split.active = tab;
        } else {
            self.tab = tab;
        }
    }

    fn below(&self, tab: Tab) -> bool {
        self.project
            .split
            .as_ref()
            .is_some_and(|s| s.tabs.contains(&tab))
    }

    fn upper_tabs(&self) -> impl Iterator<Item = Tab> + '_ {
        TABS.into_iter().filter(|&t| !self.below(t))
    }

    fn move_tab(&mut self, tab: Tab, below: bool) {
        if below == self.below(tab) {
            return;
        }
        if below {
            if self.tab == tab {
                let next = self.upper_tabs().find(|&t| t != tab);
                let Some(next) = next else {
                    self.project.split = None;
                    return;
                };
                self.tab = next;
            }
            if self.project.split.is_none() {
                self.project.panel = 0.;
            }
            let split = self.project.split.get_or_insert_with(|| Split {
                tabs: Vec::new(),
                active: tab,
            });
            split.tabs.push(tab);
            split.active = tab;
        } else if let Some(split) = &mut self.project.split {
            split.tabs.retain(|&t| t != tab);
            self.tab = tab;
            if split.tabs.is_empty() {
                self.project.split = None;
            } else if split.active == tab {
                split.active = split.tabs[0];
            }
        }
    }

    pub(super) fn panels(&mut self, ctx: &Context) {
        self.header(ctx);
        self.pair_bar(ctx);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let mut top = full;
                let mut bottom = None;
                if self.project.split.is_some() {
                    let min = 188_f32.min((full.height() - 8.).max(0.) * 0.5);
                    let max = (full.height() - min - 8.).max(min);
                    let height = if self.project.panel > 0. {
                        self.project.panel
                    } else {
                        full.height() * 0.5
                    };
                    let y = full.bottom() - height.clamp(min, max) - 4.;
                    let bar =
                        Rect::from_center_size(pos2(full.center().x, y), vec2(full.width(), 8.));
                    let drag = ui
                        .interact(bar, ui.id().with("pane divider"), Sense::drag())
                        .on_hover_cursor(CursorIcon::ResizeVertical);
                    self.project.panel =
                        (height.clamp(min, max) - drag.drag_delta().y).clamp(min, max);
                    let y = full.bottom() - self.project.panel - 4.;
                    top.max.y = y - 4.;
                    bottom = Some(Rect::from_min_max(pos2(full.left(), y + 4.), full.max));
                    let color = if drag.hovered() || drag.dragged() {
                        ACCENT
                    } else {
                        Color32::from_rgb(66, 82, 99)
                    };
                    ui.painter()
                        .hline(full.x_range(), y, Stroke::new(1.0_f32, color));
                    ui.painter().hline(
                        full.center().x - 22. ..=full.center().x + 22.,
                        y,
                        Stroke::new(3.0_f32, color),
                    );
                }
                self.pane(ui, top, false);
                if let Some(rect) = bottom
                    && self.project.split.is_some()
                {
                    self.pane(ui, rect, true);
                }
                self.drop_tab(ui, full, bottom);
            });
    }

    fn drop_tab(&mut self, ui: &Ui, full: Rect, lower: Option<Rect>) {
        let Some(tab) = self.dragging_tab else { return };
        let (pos, released, down, cancel) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_released(),
                i.pointer.primary_down(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if !down || cancel {
            self.dragging_tab = None;
        }
        let Some(pos) = pos.filter(|p| !cancel && full.contains(*p)) else {
            return;
        };
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let below = lower.map_or(pos.y > full.top() + 53., |r| pos.y >= r.top() - 4.);
        if self.below(tab) == below {
            return;
        }
        let mut target = full;
        let boundary = lower.map_or(full.center().y, |r| r.top());
        if below {
            target.min.y = boundary;
        } else {
            target.max.y = boundary - 8.;
        }
        let p = ui.painter();
        target = target.shrink(6.);
        p.rect_filled(target, 6., ACCENT.gamma_multiply(0.13));
        p.rect_stroke(target, 6., Stroke::new(1.5_f32, ACCENT), StrokeKind::Inside);
        let action = if lower.is_none() {
            "Split below"
        } else if below {
            "Move to lower tabs"
        } else {
            "Move to upper tabs"
        };
        let badge = Rect::from_center_size(target.center(), vec2(254., 36.));
        p.rect_filled(badge, 6., BAR);
        p.text(
            badge.center(),
            Align2::CENTER_CENTER,
            format!("{action}  ·  {}", tab.name()),
            FontId::proportional(15.),
            ACCENT,
        );
        if released {
            self.move_tab(tab, below);
            ui.ctx().request_repaint();
        }
    }

    fn pane(&mut self, parent: &mut Ui, rect: Rect, below: bool) {
        let mut panel = parent.new_child(UiBuilder::new().id_salt(("pane", below)).max_rect(rect));
        panel.set_clip_rect(rect.intersect(parent.clip_rect()));
        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 38.));
        panel.painter().rect_filled(bar, 0., BAR);
        let tabs = if below {
            self.project.split.as_ref().unwrap().tabs.clone()
        } else {
            self.upper_tabs().collect()
        };
        let mut right = panel.new_child(
            UiBuilder::new()
                .max_rect(bar.shrink2(vec2(12., 0.)))
                .layout(Layout::right_to_left(Align::Center)),
        );
        if below {
            if right
                .button("Merge tabs")
                .on_hover_text("Return to a single tab row")
                .clicked()
            {
                self.project.split = None;
                return;
            }
        } else if self.engine.receive_only {
            right
                .weak("Web · RX only")
                .on_hover_text("CAN transmission is disabled in the browser.");
        } else {
            self.tx.controls(&mut right, &mut self.engine);
        }
        let mut strip = bar.shrink2(vec2(10., 0.));
        strip.max.x = right.available_rect_before_wrap().right();
        strip.min.y += 6.;
        let mut row = panel.new_child(
            UiBuilder::new()
                .max_rect(strip)
                .layout(Layout::left_to_right(Align::Max)),
        );
        row.visuals_mut().widgets.hovered.expansion = 0.;
        row.visuals_mut().widgets.active.expansion = 0.;
        let compact = strip.width() < tabs.len() as f32 * 97.;
        row.spacing_mut().item_spacing.x = if compact { 1. } else { 3. };
        row.spacing_mut().button_padding.x = if compact { 6. } else { 10. };
        let mut transfer = None;
        for tab in tabs {
            let missing = if tab == Tab::Timing {
                self.engine
                    .timing
                    .rows
                    .keys()
                    .filter(|&&id| {
                        matches!(
                            self.engine.timing.status(id),
                            Some(crate::timing::Status::Never | crate::timing::Status::Missing)
                        )
                    })
                    .count()
            } else {
                0
            };
            let active = self.visible(tab);
            let mut label = RichText::new(tab.name()).strong();
            if active {
                label = label.color(ACCENT);
            }
            if missing > 0 {
                label = RichText::new(format!("Timing ({missing})"))
                    .color(row.visuals().error_fg_color);
            }
            let response = row.add(
                Button::new(label)
                    .sense(Sense::click_and_drag())
                    .min_size(vec2(if compact { 0. } else { 94. }, 32.))
                    .corner_radius(egui::CornerRadius {
                        nw: 5,
                        ne: 5,
                        sw: 0,
                        se: 0,
                    })
                    .fill(if active {
                        panel.visuals().panel_fill
                    } else {
                        Color32::from_rgb(39, 50, 64)
                    }),
            );
            if response.clicked() {
                self.activate(tab);
            }
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.dragging_tab = Some(tab);
            }
            if active {
                panel.painter().hline(
                    response.rect.x_range(),
                    response.rect.top() + 1.,
                    Stroke::new(2.0_f32, ACCENT),
                );
            }
            let action = if below {
                "Move to upper tabs"
            } else if self.project.split.is_some() {
                "Move to lower tabs"
            } else {
                "Split below"
            };
            response.context_menu(|ui| {
                if ui.button(action).clicked() {
                    transfer = Some(tab);
                    ui.close();
                }
            });
            response.on_hover_cursor(CursorIcon::Grab).on_hover_text(
                if self.project.split.is_some() {
                    "Drag to the other pane to move this tab"
                } else {
                    "Drag down to split the window"
                },
            );
        }
        panel.painter().hline(
            rect.x_range(),
            bar.bottom(),
            panel.visuals().widgets.noninteractive.bg_stroke,
        );
        let tab = if below {
            self.project.split.as_ref().unwrap().active
        } else {
            self.tab
        };
        let body = Rect::from_min_max(bar.left_bottom(), rect.max).shrink2(vec2(12., 9.));
        let mut ui = panel.new_child(UiBuilder::new().id_salt(tab).max_rect(body));
        ui.set_clip_rect(body.intersect(panel.clip_rect()));
        self.content(&mut ui, tab);
        if let Some(t) = transfer {
            self.move_tab(t, !below);
        }
    }

    fn content(&mut self, ui: &mut Ui, tab: Tab) {
        match tab {
            Tab::Interface => {
                if self.other.is_none() {
                    if self.engine.connected().is_none()
                        && self.interfaces.idle()
                        && self.project.split.is_none()
                    {
                        self.start_page(ui);
                        return;
                    }
                    self.two_bus_button(ui);
                }
                self.interfaces.ui(ui, &mut self.engine);
            }
            Tab::Receive => {
                self.trace
                    .filter_bar(ui, &mut self.engine, filters::Target::Receive);
                self.live.table(ui, &mut self.engine);
            }
            Tab::Timing => self.live.timing(ui, &mut self.engine),
            Tab::Dashboard => {
                self.live.dashboard(ui, &mut self.engine);
                if let Some(n) = self.live.locate.take() {
                    self.trace.table.select(n, true);
                    self.activate(Tab::Trace);
                }
            }
            Tab::Transmit => {
                if self.engine.receive_only {
                    ui.weak("Web session · CAN transmission is disabled. You can still prepare messages.");
                }
                self.tx.ui(ui, &mut self.engine);
            }
            Tab::Dbc => self.dbc(ui),
            Tab::Trace => self.trace_pane(ui),
        }
    }

    fn trace_pane(&mut self, ui: &mut Ui) {
        self.trace
            .filter_bar(ui, &mut self.engine, filters::Target::Trace);
        let rect = ui.available_rect_before_wrap();
        let mut table = rect;
        let mut open = self.trace.settings_open.unwrap_or(rect.height() >= 415.);
        let height = if open {
            (rect.height() - 166.).clamp(90., 195.)
        } else {
            0.
        };
        let mut bar = Rect::from_min_size(
            pos2(rect.left(), rect.bottom() - height - 29.),
            vec2(rect.width(), 29.),
        );
        if open && rect.height() < 290. {
            bar.set_top(rect.top());
            bar.set_bottom(rect.top() + 29.);
        }
        table.max.y = bar.top() - 4.;
        let mut header = ui.new_child(
            UiBuilder::new()
                .max_rect(bar)
                .layout(Layout::left_to_right(Align::Center)),
        );
        if header
            .selectable_label(open, "Recording & filters")
            .clicked()
        {
            open = !open;
            self.trace.settings_open = Some(open);
            ui.ctx().request_repaint();
        }
        if self.engine.recording {
            header.colored_label(ACCENT, "Recording");
        }
        if open && bar.bottom() < rect.bottom() {
            let settings = Rect::from_min_max(bar.left_bottom(), rect.max);
            let mut controls =
                ui.new_child(UiBuilder::new().id_salt("trace options").max_rect(settings));
            controls.set_clip_rect(settings);
            self.trace.ui(&mut controls, &mut self.engine);
        }
        if table.height() < 60. {
            return;
        }
        let mut rows = ui.new_child(UiBuilder::new().id_salt("trace rows").max_rect(table));
        rows.set_clip_rect(table);
        let before = self.trace.table.selected;
        let following = self.trace.table.follow;
        self.trace.table.ui(&mut rows, &mut self.engine);
        if !self.trace.table.follow
            && (following || before != self.trace.table.selected)
            && let Some(n) = self.trace.table.selected
            && let Ok(i) = self.engine.history.binary_search_by_key(&n, |e| e.number)
        {
            self.live.focus(&self.engine.history[i]);
        }
    }
}
