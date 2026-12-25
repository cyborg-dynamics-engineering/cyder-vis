//! One time window per chart. Rows have independent vertical scales and
//! every line in a row uses the same value-to-pixel transform.
use super::*;
use crate::lanes::{Lane, Point};
use egui::{Align2, FontId, Sense, Shape, Stroke, UiBuilder};
use std::sync::Arc;

#[derive(Clone, Default)]
pub(super) struct State {
    held: Option<Arc<Snapshot>>,
    end: Option<i64>,
    cursor: Option<i64>,
}

struct Snapshot {
    now: i64,
    lanes: Vec<Lane>,
}

impl Snapshot {
    fn new(rows: &[Row], series: &[Series], now: u64) -> Self {
        let lanes = rows
            .iter()
            .flat_map(|row| &row.lines)
            .map(|l| {
                series
                    .iter()
                    .find(|s| s.matches(l))
                    .map(Series::lane)
                    .unwrap_or_default()
            })
            .collect();
        Self {
            now: now as i64,
            lanes,
        }
    }
}

impl State {
    fn window(&self, now: i64, span: i64) -> (i64, i64) {
        let end = self
            .end
            .unwrap_or(now)
            .clamp(now.saturating_sub(30_000_000 - span), now);
        (end.saturating_sub(span), end)
    }

    fn zoom(&mut self, span: &mut i64, now: i64, zoom_in: bool) {
        let new = if zoom_in { *span / 2 } else { *span * 2 }.clamp(10_000, 30_000_000);
        if self.end.is_some() {
            let (_, right) = self.window(now, *span);
            self.end = Some(right.saturating_add((new - *span) / 2));
        }
        *span = new;
    }

    fn controls(&mut self, ui: &mut Ui, span: &mut i64, snapshot: &Arc<Snapshot>) {
        ui.spacing_mut().button_padding = vec2(6., 2.);
        ui.spacing_mut().item_spacing.x = 3.;
        ui.spacing_mut().interact_size.y = 22.;
        if ui
            .button(if self.held.is_some() {
                "Resume"
            } else {
                "Pause"
            })
            .on_hover_text("Freeze just this chart")
            .clicked()
        {
            if self.held.is_some() {
                self.held = None;
                self.end = None;
            } else {
                self.held = Some(snapshot.clone());
            }
        }
        if ui
            .button("Fit")
            .on_hover_text("Show all 30 seconds")
            .clicked()
        {
            *span = 30_000_000;
            self.end = None;
            self.cursor = None;
        }
        for (sign, zoom_in) in [("+", true), ("−", false)] {
            if ui
                .button(sign)
                .on_hover_text(if zoom_in { "Zoom in" } else { "Zoom out" })
                .clicked()
            {
                self.zoom(span, snapshot.now, zoom_in);
            }
        }
        if self.end.is_some()
            && ui
                .button("Latest")
                .on_hover_text("Return to the latest samples")
                .clicked()
        {
            self.end = None;
        }
    }
}

fn scale(row: &Row, lanes: &[Lane], left: i64, right: i64) -> (f64, f64) {
    if let Some([lo, hi]) = row.bounds {
        return (lo, hi);
    }
    let mut bounds = (f64::INFINITY, f64::NEG_INFINITY);
    for lane in lanes {
        for pt in lane.range(left, right) {
            bounds.0 = bounds.0.min(pt.value);
            bounds.1 = bounds.1.max(pt.value);
        }
    }
    let (lo, hi) = bounds;
    if lo > hi {
        return (0., 1.);
    }
    let pad = if lo == hi {
        lo.abs().mul_add(0.01, 0.001)
    } else {
        (hi - lo) * 0.1
    };
    (lo - pad, hi + pad)
}

fn axis(v: f64) -> String {
    if v.abs() >= 100_000. || (v != 0. && v.abs() < 0.01) {
        format!("{v:.1e}")
    } else {
        format!("{v:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

impl Widget {
    pub(super) fn draw_chart(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        series: &[Series],
        now: u64,
    ) -> Option<Point> {
        let snap = self
            .chart
            .held
            .clone()
            .unwrap_or_else(|| Arc::new(Snapshot::new(&self.rows, series, now)));
        let bar = Rect::from_min_max(
            area.left_top() + vec2(8., 5.),
            area.right_top() + vec2(-54., 33.),
        );
        let mut controls = ui.new_child(
            UiBuilder::new()
                .max_rect(bar)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        self.chart.controls(&mut controls, &mut self.span_us, &snap);
        let title = controls.available_rect_before_wrap();
        ui.painter_at(title).text(
            title.left_center() + vec2(4., 0.),
            Align2::LEFT_CENTER,
            &self.label,
            FontId::proportional(15.),
            Color32::from_gray(232),
        );
        let (left, right) = self.chart.window(snap.now, self.span_us);
        let p = ui.painter_at(area);
        let dim = Color32::from_rgb(154, 174, 194);
        let grid = Stroke::new(1.0_f32, Color32::from_white_alpha(24));
        let h = (area.height() - 62.) / self.rows.len() as f32;
        let mut lanes = &snap.lanes[..];
        let mut clicked = None;
        let x0 = area.left() + 64.;
        let width = area.width() - 80.;
        let x = |t: i64| x0 + width * (t.saturating_sub(left) as f64 / self.span_us as f64) as f32;
        let field = Rect::from_min_max(
            pos2(x0, area.top() + 37.),
            pos2(x0 + width, area.bottom() - 25.),
        );
        let response = ui
            .interact(field, ui.id().with("history"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Crosshair);
        if response.dragged() {
            let dt = (response.drag_delta().x / width * self.span_us as f32) as i64;
            self.chart.end = Some(right.saturating_sub(dt));
        }
        let mouse = response.hover_pos().filter(|pos| field.contains(*pos));
        let hover_us = mouse
            .map(|pos| left + ((pos.x - x0) as f64 / width as f64 * self.span_us as f64) as i64);
        let cursor = hover_us
            .or(self.chart.cursor)
            .filter(|t| (left..=right).contains(t));
        let ticks = (width / 116.).clamp(2., 12.) as usize;
        for k in 0..=ticks {
            let t = left + self.span_us * k as i64 / ticks as i64;
            let align = if k == ticks {
                Align2::RIGHT_CENTER
            } else {
                Align2::LEFT_CENTER
            };
            p.text(
                pos2(x(t), area.bottom() - 13.),
                align,
                format!("{:.3} s", t as f64 / 1e6),
                FontId::monospace(10.),
                dim,
            );
        }
        let mut tip = String::new();
        let mut picked = f32::INFINITY;
        for (i, row) in self.rows.iter().enumerate() {
            let (row_lanes, remaining) = lanes.split_at(row.lines.len());
            lanes = remaining;
            let top = field.top() + i as f32 * h;
            let rect = Rect::from_min_size(pos2(x0, top + 24.), vec2(width, h - 30.));
            let (lo, hi) = scale(row, row_lanes, left, right);
            let y = |v: f64| {
                rect.bottom() - rect.height() * (((v - lo) / (hi - lo)).clamp(-1., 2.) as f32)
            };
            for (level, v) in [
                (rect.top(), hi),
                (rect.center().y, (hi + lo) * 0.5),
                (rect.bottom(), lo),
            ] {
                p.hline(rect.x_range(), level, grid);
                p.text(
                    pos2(x0 - 7., level),
                    Align2::RIGHT_CENTER,
                    axis(v),
                    FontId::monospace(10.),
                    dim,
                );
            }
            for k in 0..=ticks {
                p.vline(x0 + width * k as f32 / ticks as f32, rect.y_range(), grid);
            }
            let graph = ui.painter_at(rect.expand(1.));
            let legend = ui.painter_at(Rect::from_min_size(
                pos2(area.left() + 10., top),
                vec2(area.width() - 20., 22.),
            ));
            let mut lx = area.left() + 13.;
            for (line, lane) in row.lines.iter().zip(row_lanes) {
                let color = rgb(line.color);
                let points = lane.range(left, right);
                let current = cursor
                    .and_then(|t| lane.nearest(t))
                    .filter(|pt| (left..=right).contains(&pt.us))
                    .or_else(|| points.last().copied());
                let value = current.map_or_else(|| "—".into(), |pt| self.value(pt.value));
                let name = format!("{}  {} {}", line.label, value, lane.unit);
                legend.circle_filled(pos2(lx + 3., top + 11.), 3., color);
                lx = legend
                    .text(
                        pos2(lx + 12., top + 11.),
                        Align2::LEFT_CENTER,
                        &name,
                        FontId::proportional(13.),
                        color,
                    )
                    .right()
                    + 16.;
                if mouse.is_some_and(|pos| rect.contains(pos)) {
                    tip.push_str(&format!("{name}\n"));
                }
                let mut path = Vec::new();
                let flush = |path: &mut Vec<Pos2>| {
                    if path.len() == 1 {
                        graph.circle_filled(path[0], 2., color);
                    }
                    if path.len() > 1 {
                        graph.add(Shape::line(
                            std::mem::take(path),
                            Stroke::new(1.8_f32, color),
                        ));
                    }
                    path.clear();
                };
                let mut gaps = lane.gaps.partition_point(|t| *t < left);
                for pt in points {
                    while gaps < lane.gaps.len() && lane.gaps[gaps] <= pt.us {
                        flush(&mut path);
                        graph.vline(
                            x(lane.gaps[gaps]),
                            rect.y_range(),
                            Stroke::new(1.0_f32, Color32::LIGHT_RED),
                        );
                        gaps += 1;
                    }
                    path.push(pos2(x(pt.us), y(pt.value)));
                }
                flush(&mut path);
                if let Some(t) = cursor
                    && let Some(pt) = lane.nearest(t).filter(|p| (left..=right).contains(&p.us))
                {
                    graph.circle_filled(pos2(x(pt.us), y(pt.value)), 3., color);
                    if response.clicked()
                        && let Some(pos) = mouse.filter(|p| rect.contains(*p))
                    {
                        let dist = (pos.y - y(pt.value)).abs();
                        if dist < picked {
                            picked = dist;
                            clicked = Some(pt);
                        }
                    }
                }
            }
            if let Some(t) = cursor {
                graph.vline(
                    x(t),
                    rect.y_range(),
                    Stroke::new(1.0_f32, Color32::from_white_alpha(155)),
                );
            }
        }
        if let Some(pt) = clicked {
            self.chart.cursor = Some(pt.us);
        }
        if let Some(t) = hover_us
            && !tip.is_empty()
        {
            response.on_hover_text(format!(
                "{:.6} s\n{tip}Drag to pan · Click for source frame",
                t as f64 / 1e6
            ));
        }
        clicked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_scale_uses_visible_samples_from_all_lines_but_only_one_row() {
        let lane = |values: &[f64]| Lane {
            points: values
                .iter()
                .enumerate()
                .map(|(n, &value)| Point {
                    us: n as i64,
                    value,
                    source: None,
                })
                .collect(),
            ..Default::default()
        };
        let lanes = [
            lane(&[9000., 1., 3.]),
            lane(&[-500., -10., 10.]),
            lane(&[9., 500., 520.]),
        ];
        let mut row = Row {
            lines: vec![],
            bounds: None,
        };
        let (lo, hi) = scale(&row, &lanes[..2], 1, 2);
        assert!(lo < -10. && hi > 10. && hi < 20.);
        assert!(scale(&row, &lanes[2..], 1, 2).0 > 490.);
        row.bounds = Some([-1., 1.]);
        assert_eq!(scale(&row, &lanes[..2], 1, 2), (-1., 1.));
    }
}
