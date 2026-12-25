use super::*;
use crate::lanes::Point;
use egui::scroll_area::ScrollBarVisibility;
use egui::{
    Align2, CursorIcon, FontId, Painter, ScrollArea, Sense, Shape, Stroke, StrokeKind, UiBuilder,
};

pub(super) struct Grab {
    pub(super) widget: usize,
    resize: bool,
    origin: Rect,
    pointer: Pos2,
}

impl Sheet {
    fn drag(&mut self, grab: &Grab, pos: Pos2) {
        let delta = pos - grab.pointer;
        let original = grab.origin;
        if grab.resize {
            let corner = self.align(original.max.to_vec2() + delta);
            let w = &mut self.widgets[grab.widget];
            w.size = (corner - original.min.to_vec2())
                .max(w.minimum())
                .min(Vec2::splat(EXTENT) - original.min.to_vec2())
                .into();
        } else {
            let at = self.align(original.min.to_vec2() + delta);
            self.widgets[grab.widget].position = at
                .max(Vec2::ZERO)
                .min(Vec2::splat(EXTENT) - original.size())
                .into();
        }
    }
}

fn dots(p: &Painter, origin: Pos2, viewport: Rect, grid: u32) {
    let step = grid as f32;
    let visible = viewport.translate(origin.to_vec2());
    p.rect_filled(visible, 0., Color32::from_rgb(15, 21, 30));
    let first = (viewport.min.to_vec2() / step).ceil();
    for y in first.y as i32..=(viewport.max.y / step) as i32 {
        for x in first.x as i32..=(viewport.max.x / step) as i32 {
            let major = x % 4 == 0 && y % 4 == 0;
            let c = if major {
                Color32::from_rgb(68, 89, 109)
            } else {
                Color32::from_rgb(44, 59, 76)
            };
            p.circle_filled(
                origin + vec2(x as f32, y as f32) * step,
                if major { 1.25 } else { 1. },
                c,
            );
        }
    }
}

impl Dashboard {
    pub(super) fn canvas(&mut self, ui: &mut Ui, series: &[Series], now: u64) -> Option<Point> {
        let mut scroll = ScrollArea::both()
            .id_salt("dashboard sheet")
            .auto_shrink([false, false])
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible);
        if let Some(offset) = self.offset.take() {
            scroll = scroll.scroll_offset(offset);
        }
        let mut clicked = None;
        scroll.show_viewport(ui, |ui, viewport| {
            self.viewport = Some(viewport);
            let origin = ui.min_rect().min;
            ui.set_min_size(Vec2::splat(EXTENT));
            dots(ui.painter(), origin, viewport, self.sheet.grid);
            if self.sheet.widgets.is_empty() {
                let center = origin + viewport.center().to_vec2();
                ui.painter().text(
                    center - vec2(0., 12.),
                    Align2::CENTER_CENTER,
                    "Build your dashboard",
                    FontId::proportional(20.),
                    Color32::from_rgb(206, 221, 232),
                );
                ui.painter().text(
                    center + vec2(0., 15.),
                    Align2::CENTER_CENTER,
                    "Add a widget or click a signal in Receive to create a chart.",
                    FontId::proportional(14.),
                    Color32::from_rgb(151, 171, 191),
                );
            }
            if let Some(i) = self.reveal.take()
                && let Some(w) = self.sheet.widgets.get(i)
            {
                let rect = w.rect();
                if !viewport.contains_rect(rect) {
                    self.offset = Some(
                        (rect.min.to_vec2() - Vec2::splat(self.sheet.grid as f32)).max(Vec2::ZERO),
                    );
                    ui.ctx().request_repaint();
                }
            }
            if let Some(grab) = &self.grab {
                let (pointer, down) =
                    ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
                if let Some(pos) = pointer {
                    self.sheet.drag(grab, pos - origin.to_vec2());
                    if down {
                        // Scroll with the pointer at the canvas edge, keeping the grab point fixed.
                        let edge = viewport.translate(origin.to_vec2()).shrink(18.);
                        let delta =
                            (pos - edge.clamp(pos)).clamp(Vec2::splat(-14.), Vec2::splat(14.));
                        if delta != Vec2::ZERO {
                            self.offset = Some((viewport.min.to_vec2() + delta).max(Vec2::ZERO));
                            ui.ctx().request_repaint();
                        }
                    }
                }
                if !down {
                    self.grab = None;
                }
            }
            let mut raise = None;
            for (i, w) in self.sheet.widgets.iter_mut().enumerate() {
                let area = w.rect().translate(origin.to_vec2());
                if !ui.is_rect_visible(area) {
                    continue;
                }
                let mut item = ui.new_child(UiBuilder::new().id_salt(("widget", i)).max_rect(area));
                item.set_clip_rect(area.intersect(ui.clip_rect()));
                let id = item.id();
                let active =
                    self.editing == Some(i) || self.grab.as_ref().is_some_and(|g| g.widget == i);
                let hover = item.rect_contains_pointer(area);
                let text = w.kind == Kind::Text;
                let p = item.painter().clone();
                if !text {
                    p.rect_filled(area, 7., rgb(w.background));
                }
                if active || hover || !text {
                    let stroke = if active {
                        ACCENT
                    } else if hover {
                        Color32::from_rgb(104, 132, 157)
                    } else {
                        Color32::from_rgb(54, 70, 88)
                    };
                    p.rect_stroke(area, 7., Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
                }
                let handle = Rect::from_min_size(area.max - vec2(19., 19.), vec2(19., 19.));
                let drag_area = if w.kind == Kind::Chart {
                    Rect::from_min_size(area.min, vec2(area.width() - 50., 35.))
                } else {
                    area
                };
                let response = item
                    .interact(drag_area, id.with("move"), Sense::click_and_drag())
                    .on_hover_cursor(CursorIcon::Grab);
                if response.double_clicked() || response.secondary_clicked() {
                    raise = Some(i);
                    self.editing = Some(i);
                    self.picker = None;
                }
                if w.kind == Kind::Chart {
                    if let Some(pt) = w.draw_chart(&mut item, area, series, now) {
                        clicked = Some(pt);
                    }
                } else {
                    let source = w
                        .lines()
                        .next()
                        .and_then(|l| series.iter().find(|s| s.matches(l)));
                    w.draw_readout(&p, area, source);
                }
                if !text || hover || active {
                    let edit =
                        Rect::from_min_size(area.right_top() + vec2(-47., 8.), vec2(40., 22.));
                    item.spacing_mut().button_padding = vec2(4., 2.);
                    if item
                        .put(
                            edit,
                            egui::Button::new(RichText::new("Edit").size(12.)).small(),
                        )
                        .on_hover_text("Edit label, colors and display")
                        .clicked()
                    {
                        raise = Some(i);
                        self.editing = Some(i);
                        self.picker = None;
                    }
                    for d in [6., 11.] {
                        let corner = area.max - vec2(4., 4.);
                        p.line_segment(
                            [corner - vec2(0., d), corner - vec2(d, 0.)],
                            Stroke::new(1.5_f32, Color32::from_rgb(114, 136, 158)),
                        );
                    }
                }
                let resize = item
                    .interact(handle, id.with("resize"), Sense::drag())
                    .on_hover_cursor(CursorIcon::ResizeNwSe);
                if (response.drag_started_by(egui::PointerButton::Primary)
                    || resize.drag_started_by(egui::PointerButton::Primary))
                    && let Some(start) = ui.input(|input| input.pointer.press_origin())
                {
                    raise = Some(i);
                    self.grab = Some(Grab {
                        widget: i,
                        resize: resize.drag_started(),
                        origin: w.rect(),
                        pointer: start - origin.to_vec2(),
                    });
                    ui.ctx().request_repaint();
                }
                if self
                    .grab
                    .as_ref()
                    .is_some_and(|g| g.widget == i && !g.resize)
                {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
            }
            // An edited readout can grow into a chart. Keep the entire new
            // header reachable even if it overlaps a neighboring widget.
            if let Some(i) = raise
                && self.picker.is_none()
                && i + 1 < self.sheet.widgets.len()
            {
                self.sheet.widgets[i..].rotate_left(1);
                let last = self.sheet.widgets.len() - 1;
                self.editing = self.editing.map(|n| match n.cmp(&i) {
                    std::cmp::Ordering::Equal => last,
                    std::cmp::Ordering::Greater => n - 1,
                    std::cmp::Ordering::Less => n,
                });
                if let Some(grab) = &mut self.grab {
                    grab.widget = last;
                }
                ui.ctx().request_repaint();
            }
        });
        clicked
    }
}

const MUTED: Color32 = Color32::from_rgb(158, 177, 195);
const TRACK: Color32 = Color32::from_rgb(50, 65, 82);

impl Widget {
    fn draw_readout(&self, p: &Painter, area: Rect, series: Option<&Series>) {
        if self.kind == Kind::Text {
            let galley = p.layout(
                self.label.clone(),
                FontId::proportional(self.text_size),
                rgb(self.color),
                area.width() - 12.,
            );
            p.galley(area.min + vec2(6., 5.), galley, rgb(self.color));
            return;
        }
        let color = rgb(self.rows[0].lines[0].color);
        let value = series.and_then(|s| s.latest).filter(|v| v.is_finite());
        let unit = series.map_or("", |s| s.unit.as_str());
        let caption = value.map_or_else(|| "—".into(), |v| self.value(v));
        let label = Rect::from_min_size(area.min + vec2(14., 7.), vec2(area.width() - 68., 24.));
        p.with_clip_rect(p.clip_rect().intersect(label)).text(
            label.left_center(),
            Align2::LEFT_CENTER,
            &self.label,
            FontId::proportional(15.),
            Color32::from_gray(230),
        );
        let rect = Rect::from_min_max(area.min + vec2(15., 36.), area.max - vec2(15., 12.));
        let [min, max] = self.range;
        let fraction = value.map_or(0., |v| ((v - min) / (max - min)).clamp(0., 1.) as f32);
        let size = (rect.width() / (caption.len().max(3) as f32 * 0.65))
            .min(rect.height() * 0.6)
            .clamp(13., 88.);
        match self.kind {
            Kind::Value => {
                let center = rect.center() - vec2(0., if unit.is_empty() { 0. } else { 9. });
                p.text(
                    center,
                    Align2::CENTER_CENTER,
                    caption,
                    FontId::monospace(size),
                    color,
                );
                p.text(
                    rect.center_bottom(),
                    Align2::CENTER_BOTTOM,
                    unit,
                    FontId::proportional(14.),
                    MUTED,
                );
            }
            Kind::Indicator => {
                let on = value.is_some_and(|v| v >= self.threshold);
                let r = (rect.height() * 0.28).min(rect.width() * 0.14);
                let center = rect.left_center() + vec2(r + 4., 0.);
                let light = if on { color } else { TRACK };
                p.circle_filled(center, r + 4., light.gamma_multiply(0.25));
                p.circle_filled(center, r, light);
                let x = center.x + r + 16.;
                p.text(
                    pos2(x, center.y - 9.),
                    Align2::LEFT_CENTER,
                    if value.is_none() {
                        "—"
                    } else if on {
                        "ON"
                    } else {
                        "OFF"
                    },
                    FontId::proportional(20.),
                    if on { color } else { MUTED },
                );
                p.text(
                    pos2(x, center.y + 12.),
                    Align2::LEFT_CENTER,
                    format!("{caption} {unit}"),
                    FontId::monospace(12.),
                    MUTED,
                );
            }
            Kind::Bar => {
                let bar = Rect::from_center_size(
                    rect.center() + vec2(0., rect.height() * 0.09),
                    vec2(rect.width(), (rect.height() * 0.2).clamp(7., 32.)),
                );
                p.text(
                    rect.left_top(),
                    Align2::LEFT_TOP,
                    format!("{caption} {unit}"),
                    FontId::monospace((size * 0.54).clamp(12., 32.)),
                    color,
                );
                p.rect_filled(bar, 4., TRACK);
                if fraction > 0. {
                    p.rect_filled(
                        Rect::from_min_size(bar.min, vec2(bar.width() * fraction, bar.height())),
                        4.,
                        color,
                    );
                }
                for (pos, align, v) in [
                    (rect.left_bottom(), Align2::LEFT_BOTTOM, min),
                    (rect.right_bottom(), Align2::RIGHT_BOTTOM, max),
                ] {
                    p.text(pos, align, format!("{v}"), FontId::monospace(11.), MUTED);
                }
            }
            Kind::Gauge => {
                let r = (rect.width() * 0.43).min(rect.height() * 0.62);
                let origin = rect.center() + vec2(0., r * 0.25);
                let at = |t: f32, length: f32| {
                    origin + Vec2::angled(std::f32::consts::PI * (0.82 + 1.36 * t)) * r * length
                };
                let arc = |end: f32, c| {
                    p.add(Shape::line(
                        (0..=72).map(|k| at(k as f32 / 72. * end, 1.)).collect(),
                        Stroke::new(r * 0.09, c),
                    ));
                };
                arc(1., TRACK);
                if fraction > 0. {
                    arc(fraction, color);
                }
                for k in 0..=20 {
                    let t = k as f32 / 20.;
                    p.line_segment(
                        [at(t, 0.88), at(t, if k % 5 == 0 { 0.73 } else { 0.81 })],
                        Stroke::new(1.3_f32, MUTED),
                    );
                }
                if value.is_some() {
                    p.line_segment([origin, at(fraction, 0.68)], Stroke::new(2.5_f32, color));
                    p.circle_filled(origin, 4., color);
                }
                for (t, v) in [(0., min), (1., max)] {
                    p.text(
                        at(t, 1.) + vec2(0., 6.),
                        Align2::CENTER_TOP,
                        format!("{v}"),
                        FontId::monospace(10.),
                        MUTED,
                    );
                }
                p.text(
                    origin + vec2(0., r * 0.37),
                    Align2::CENTER_CENTER,
                    caption,
                    FontId::monospace((r * 0.26).clamp(13., 42.)),
                    color,
                );
                p.text(
                    rect.center_bottom(),
                    Align2::CENTER_BOTTOM,
                    unit,
                    FontId::proportional(12.),
                    MUTED,
                );
            }
            _ => {}
        }
    }
}
