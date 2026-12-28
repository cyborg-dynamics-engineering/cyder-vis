//! One compact toolbar in the main window's caption. Tool windows keep OS frames.
// Window handling adapted from JacaPlan, copyright (c) 2026 Ryan Marple. See NOTICE.
#[cfg(not(target_arch = "wasm32"))]
use super::{ACCENT, Tab, about};
use super::{App, BAR};
#[cfg(not(target_arch = "wasm32"))]
use egui::RichText;
use egui::{
    Align, Context, CursorIcon, Layout, Pos2, Rect, ResizeDirection, Sense, Stroke, Ui,
    ViewportBuilder, ViewportCommand, pos2, vec2,
};

#[cfg(windows)]
#[path = "titlebar/windows.rs"]
mod windows;

const HEIGHT: f32 = 36.;
const BUTTON_WIDTH: f32 = 43.;

fn custom() -> bool {
    static CUSTOM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CUSTOM.get_or_init(|| {
        cfg!(test)
            || (!cfg!(target_os = "macos")
                && std::env::var("CYDERVIS_TITLEBAR").as_deref() != Ok("system"))
    })
}

pub(super) fn viewport(builder: ViewportBuilder) -> ViewportBuilder {
    builder.with_decorations(!custom())
}

#[cfg(windows)]
pub(super) fn install(cc: &eframe::CreationContext<'_>) {
    if custom() {
        windows::install(cc);
    }
}

fn native_frame() -> bool {
    #[cfg(windows)]
    return windows::installed();
    #[cfg(not(windows))]
    false
}

impl App {
    pub(super) fn header(&mut self, ctx: &Context) {
        let (fullscreen, maximized) = ctx.input(|i| {
            (
                i.viewport().fullscreen == Some(true),
                i.viewport().maximized == Some(true),
            )
        });
        let mut drag = Rect::NOTHING;
        let mut maximize = Rect::NOTHING;
        egui::TopBottomPanel::top("titlebar")
            .exact_height(HEIGHT)
            .frame(egui::Frame::new().fill(BAR))
            .show(ctx, |ui| {
                let mut row = ui.max_rect();
                if !cfg!(target_arch = "wasm32") && custom() && !fullscreen {
                    let width = BUTTON_WIDTH.min(row.width() / 9.);
                    row.max.x -= 3. * width;
                    maximize = buttons(ui, row.right(), width, maximized);
                }
                row = row.shrink2(vec2(9., 0.));
                ui.spacing_mut().item_spacing.x = 7.;
                ui.spacing_mut().button_padding = vec2(8., 3.);
                ui.spacing_mut().interact_size.y = 23.;
                let compact = row.width() < 570. || (self.engine.recording && row.width() < 770.);
                let mut right = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(row)
                        .layout(Layout::right_to_left(Align::Center)),
                );
                #[cfg(target_arch = "wasm32")]
                self.browser_help(&mut right);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.updates.version_button(&mut right);
                    self.about.button(&mut right);

                    if !compact {
                        about::report_button(&mut right);
                    }
                }

                row.max.x = right.available_rect_before_wrap().right();
                let mut left = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(row)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                left.set_clip_rect(row.intersect(ui.clip_rect()));
                // The mark occupies only the middle half of icon_flat.png.
                // Sample a square around it and leave the window icon unchanged.
                left.add(
                    egui::Image::new((self.icon.id(), vec2(30., 30.)))
                        .uv(Rect::from_center_size(pos2(0.494, 0.5), vec2(0.54, 0.54)))
                        .alt_text("Cyborg Autonomy"),
                );
                self.main_menu(&mut left, compact);
                left.separator();
                self.connection_status(&mut left);
                // Only empty caption space can initiate a drag, including when
                // the connection changes or the status must be truncated.
                let gap = left.available_rect_before_wrap().intersect(row);
                if (cfg!(target_arch = "wasm32") || custom()) && gap.is_positive() {
                    let center = ui.max_rect().center();
                    if gap.left() + 42. < center.x && center.x + 42. < gap.right() {
                        ui.painter().text(
                            center,
                            egui::Align2::CENTER_CENTER,
                            "CyderVis",
                            egui::FontId::proportional(13.),
                            ui.visuals().weak_text_color(),
                        );
                    }
                    if !cfg!(target_arch = "wasm32") && !fullscreen {
                        drag = gap;
                        if !native_frame() {
                            let response =
                                ui.interact(gap, ui.id().with("move"), Sense::click_and_drag());
                            if response.double_clicked() {
                                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                            } else if response.drag_started_by(egui::PointerButton::Primary) {
                                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                            }
                        }
                    }
                }
            });
        #[cfg(windows)]
        windows::update(ctx, drag, maximize, fullscreen);
        #[cfg(not(windows))]
        let _ = (drag, maximize);
    }

    fn main_menu(&mut self, ui: &mut Ui, compact: bool) {
        let (_, rect) = ui.allocate_space(vec2(28., 26.));
        let button = ui.interact(rect, egui::Id::new("main-menu"), Sense::click());
        button
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Main menu"));
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&button));
        if open || button.hovered() || button.has_focus() {
            ui.painter()
                .rect_filled(rect, 4, ui.visuals().widgets.hovered.bg_fill);
        }
        let center = rect.center();
        for dy in [-5., 0., 5.] {
            ui.painter().hline(
                center.x - 7.5..=center.x + 7.5,
                center.y + dy,
                Stroke::new(1.5_f32, ui.visuals().text_color()),
            );
        }
        let button = button.on_hover_cursor(CursorIcon::PointingHand);
        egui::Popup::menu(&button).width(216.).show(|ui| {
            ui.spacing_mut().button_padding = vec2(8., 5.);
            #[cfg(target_arch = "wasm32")]
            self.browser_menu(ui, compact);
            #[cfg(not(target_arch = "wasm32"))]
            {
                if ui.button("DBC settings").clicked() {
                    self.activate(Tab::Dbc);
                    ui.close();
                }
                if let Some(path) = &self.engine.dbc_path {
                    ui.add(
                        egui::Label::new(
                            RichText::new(path.file_name().unwrap_or_default().to_string_lossy())
                                .weak(),
                        )
                        .truncate(),
                    )
                    .on_hover_text(path.display().to_string());
                }
                self.dbc_actions(ui);
                if ui.button("Open DBC tool…").clicked() {
                    self.editor.open(ui.ctx());
                    ui.close();
                }
                if ui.button("MF4 viewer").clicked() {
                    self.viewer.open(ui.ctx());
                    ui.close();
                }
                ui.separator();
                self.project_menu(ui);
                ui.separator();
                ui.hyperlink_to("User manual", about::MANUAL);
                if ui.button("Check for updates…").clicked() {
                    self.updates.open(ui.ctx(), true);
                    ui.close();
                }
                if compact {
                    about::report_button(ui);
                }
            }
        });
        if !open {
            button.on_hover_text("Main menu · DBC settings and MF4 viewer");
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn connection_status(&mut self, ui: &mut Ui) {
        let engine = &mut self.engine;
        let Some(name) = engine.connected() else {
            let (rect, _) = ui.allocate_exact_size(vec2(9., 9.), Sense::hover());
            ui.painter().circle_stroke(
                rect.center(),
                3.5,
                Stroke::new(1.3_f32, ui.visuals().weak_text_color()),
            );
            if self.project.example.is_some() && engine.interface().is_empty() {
                ui.colored_label(ACCENT, "Demonstration · Offline");
            } else {
                ui.weak("Disconnected");
            }
            return;
        };
        let rate = (engine.bitrate != 0).then(|| format!("{} kbit/s", engine.bitrate / 1000));
        let load = engine.load.map(|v| format!("{v:.1}% load"));
        let (dot, _) = ui.allocate_exact_size(vec2(9., 9.), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4., ACCENT);
        let room = ui.available_width() - if engine.recording { 370. } else { 163. };
        let show_metrics = room > 294.;
        let width = (room - if show_metrics { 170. } else { 0. }).clamp(52., 195.);
        let details = [Some(name), rate.as_deref(), load.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        ui.add_sized(
            [width, 23.],
            egui::Label::new(RichText::new(name).strong())
                .halign(Align::Min)
                .truncate(),
        )
        .on_hover_text(details);
        if show_metrics {
            for metric in [rate, load].into_iter().flatten() {
                ui.weak(metric);
            }
        }
        if ui.button("Disconnect").clicked() {
            engine.disconnect();
        }
        if engine.recording {
            ui.colored_label(ui.visuals().error_fg_color, engine.recording_scope.label());
            if ui
                .button(RichText::new("Stop recording").color(ui.visuals().error_fg_color))
                .clicked()
                && let Err(error) = engine.stop_recording()
            {
                engine.error(error);
            }
        }
    }
}

fn buttons(ui: &mut Ui, left: f32, width: f32, maximized: bool) -> Rect {
    let thickness = 1.2_f32;
    let mut maximize = Rect::NOTHING;
    for (index, (label, command)) in [
        ("Minimize", ViewportCommand::Minimized(true)),
        (
            if maximized { "Restore" } else { "Maximize" },
            ViewportCommand::Maximized(!maximized),
        ),
        ("Close", ViewportCommand::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = Rect::from_min_size(
            pos2(left + index as f32 * width, ui.max_rect().top()),
            vec2(width, HEIGHT),
        );
        let response = ui.interact(rect, ui.id().with(index), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        let hover = response.hovered() || response.has_focus();
        #[cfg(windows)]
        let hover = hover || (index == 1 && windows::max_hovered());
        if index == 1 {
            maximize = rect;
        }
        let painter = ui.painter();
        if hover {
            let fill = if response.is_pointer_button_down_on() {
                ui.visuals().widgets.active.bg_fill
            } else {
                ui.visuals().widgets.hovered.bg_fill
            };
            painter.rect_filled(rect, 0, fill);
        }
        let stroke = Stroke::new(
            thickness,
            if index == 2 && hover {
                ui.visuals().error_fg_color
            } else {
                ui.visuals().text_color()
            },
        );
        let icon = Rect::from_center_size(rect.center(), vec2(10.0, 10.0));
        match index {
            0 => {
                painter.hline(icon.x_range(), icon.center().y, stroke);
            }
            1 => {
                let mut front = icon;
                if maximized {
                    front.min.y += 2.5;
                    front.max.x -= 2.5;
                    painter
                        .line_segment([icon.left_top() + vec2(2.5, 0.0), icon.right_top()], stroke);
                    painter.line_segment(
                        [icon.right_top(), icon.right_bottom() - vec2(0.0, 2.5)],
                        stroke,
                    );
                }
                painter.rect_stroke(front, 0, stroke, egui::StrokeKind::Inside);
            }
            _ => {
                painter.line_segment([icon.left_top(), icon.right_bottom()], stroke);
                painter.line_segment([icon.left_bottom(), icon.right_top()], stroke);
            }
        }
        if response.on_hover_text(label).clicked() {
            // eframe delivers a regular close request next frame. The active
            // editor can cancel it for unsaved work just like Alt+F4.
            ui.ctx().send_viewport_cmd(command);
        }
    }
    maximize
}

fn edge(rect: Rect, pos: Pos2, border: f32) -> Option<ResizeDirection> {
    use ResizeDirection::*;
    if !rect.contains(pos) {
        return None;
    }
    let left = pos.x < rect.left() + border;
    let right = pos.x >= rect.right() - border;
    let top = pos.y < rect.top() + border;
    let bottom = pos.y >= rect.bottom() - border;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(NorthWest),
        (_, true, true, _) => Some(NorthEast),
        (true, _, _, true) => Some(SouthWest),
        (_, true, _, true) => Some(SouthEast),
        (true, ..) => Some(West),
        (_, true, ..) => Some(East),
        (_, _, true, _) => Some(North),
        (_, _, _, true) => Some(South),
        _ => None,
    }
}

fn client_resize(viewport: &egui::ViewportInfo) -> bool {
    custom()
        && !native_frame()
        && viewport.maximized != Some(true)
        && viewport.fullscreen != Some(true)
}

/// Take the press before egui can send it to a control touching the border.
pub(super) fn resize_input(ctx: &Context, input: &mut egui::RawInput) {
    if input.viewport_id != egui::ViewportId::ROOT || !client_resize(input.viewport()) {
        return;
    }
    let Some(rect) = input.screen_rect else {
        return;
    };
    input.events.retain(|event| {
        if let egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            ..
        } = event
            && let Some(direction) = edge(rect, *pos, 4.0 / ctx.zoom_factor())
        {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
            return false;
        }
        true
    });
}

pub(super) fn resize_cursor(ctx: &Context) {
    use ResizeDirection::*;
    let border = 4.0 / ctx.zoom_factor();
    if let Some(direction) = ctx.input(|i| {
        if !client_resize(i.viewport()) || i.pointer.any_down() {
            return None;
        }
        edge(i.screen_rect(), i.pointer.hover_pos()?, border)
    }) {
        ctx.set_cursor_icon(match direction {
            North | South => CursorIcon::ResizeVertical,
            East | West => CursorIcon::ResizeHorizontal,
            NorthEast | SouthWest => CursorIcon::ResizeNeSw,
            NorthWest | SouthEast => CursorIcon::ResizeNwSe,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_targets_are_limited_to_the_window_border() {
        use ResizeDirection::*;
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(820.0, 560.0));
        for (x, y, direction) in [
            (1.0, 1.0, NorthWest),
            (400.0, 1.0, North),
            (819.0, 1.0, NorthEast),
            (1.0, 270.0, West),
            (819.0, 270.0, East),
            (1.0, 559.0, SouthWest),
            (400.0, 559.0, South),
            (819.0, 559.0, SouthEast),
        ] {
            assert_eq!(edge(rect, pos2(x, y), 4.0), Some(direction));
        }
        assert_eq!(edge(rect, pos2(800.0, 15.0), 4.0), None);
        assert_eq!(edge(rect, pos2(-1.0, 15.0), 4.0), None);
    }

    #[test]
    fn resize_presses_bypass_the_toolbar_only_while_windowed() {
        let ctx = Context::default();
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(820.0, 560.0))),
            ..Default::default()
        };
        let press = egui::Event::PointerButton {
            pos: pos2(815.0, 2.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        let root = egui::ViewportId::ROOT;
        input.events.push(press);
        input.viewports.get_mut(&root).unwrap().maximized = Some(true);
        resize_input(&ctx, &mut input);
        assert_eq!(input.events.len(), 1);
        input.viewports.get_mut(&root).unwrap().maximized = Some(false);
        resize_input(&ctx, &mut input);
        assert!(input.events.is_empty());
        let out = ctx.run(input, |_| {});
        assert!(
            out.viewport_output[&root]
                .commands
                .contains(&ViewportCommand::BeginResize(ResizeDirection::North))
        );
    }
}
