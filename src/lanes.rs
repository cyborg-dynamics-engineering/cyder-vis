//! Shared read-only sample lanes for live analysis and recording playback.
//! All sample positions and cursor differences use integer microseconds.
use crate::timestamps::format_seconds;

#[test]
fn timeline_voltage_scale_is_independent_of_speed() {
    let points = |a, b| {
        [
            Point {
                us: 0,
                value: a,
                source: None,
            },
            Point {
                us: 12000,
                value: b,
                source: None,
            },
        ]
    };
    let (low, high) = Lane::scale(&points(48., 48.05));
    assert!(low < 48. && high > 48.05 && high - low < 0.06);
    let (low, high) = Lane::scale(&points(6000., 6020.));
    assert!(low < 6000. && high > 6020.);
}
use egui::{Align2, Color32, FontId, Sense, Stroke, Ui, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub us: i64,
    pub value: f64,
    pub source: Option<u64>,
}

#[derive(Default)]
pub struct Lane {
    pub name: String,
    pub unit: String,
    pub color: Option<Color32>,
    pub points: Vec<Point>,
    pub reduced: bool,
    pub gaps: Vec<i64>,
}

impl Lane {
    pub(crate) fn range(&self, left: i64, right: i64) -> &[Point] {
        let a = self.points.partition_point(|p| p.us < left);
        let b = self.points.partition_point(|p| p.us <= right);
        &self.points[a..b]
    }

    pub fn nearest(&self, us: i64) -> Option<Point> {
        let i = self.points.partition_point(|p| p.us < us);
        self.points[i.saturating_sub(1)..(i + 1).min(self.points.len())]
            .iter()
            .min_by_key(|p| us.abs_diff(p.us))
            .copied()
    }

    pub(crate) fn scale(points: &[Point]) -> (f64, f64) {
        if points.is_empty() {
            return (0., 1.);
        }
        let (low, high) = points
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                (a.min(p.value), b.max(p.value))
            });
        let pad = if low == high {
            low.abs().mul_add(0.01, 1e-6)
        } else {
            (high - low) * 0.08
        };
        (low - pad, high + pad)
    }

    pub fn finish(&mut self) {
        self.points.sort_by_key(|p| p.us);
        let mut intervals: Vec<_> = self
            .points
            .windows(2)
            .filter_map(|w| {
                let d = w[1].us.abs_diff(w[0].us);
                (d > 0).then_some(d)
            })
            .take(4096)
            .collect();
        if !intervals.is_empty() {
            intervals.sort_unstable();
            let threshold = intervals[(intervals.len() - 1) / 2].saturating_mul(3);
            self.gaps.extend(
                self.points
                    .windows(2)
                    .filter(|w| w[1].us.abs_diff(w[0].us) > threshold)
                    .map(|w| w[1].us),
            );
        }
        self.gaps.sort_unstable();
    }
}

#[derive(Clone)]
struct Cursor {
    point: Point,
    name: String,
    unit: String,
}

#[derive(Default)]
pub struct View {
    pub span: i64,
    pub center: Option<i64>,
    pub playhead: Option<i64>,
    cursors: [Option<Cursor>; 2],
    second: bool,
}

impl View {
    pub fn event(&mut self, us: i64) {
        self.cursors[usize::from(self.second)] = Some(Cursor {
            point: Point {
                us,
                value: f64::NAN,
                source: None,
            },
            name: "Event".into(),
            unit: String::new(),
        });
        self.second = !self.second;
        self.focus(us);
    }
    pub fn select(&mut self, lane: &Lane, us: i64) -> Option<Point> {
        let p = lane.nearest(us)?;
        self.cursors[usize::from(self.second)] = Some(Cursor {
            point: p,
            name: lane.name.clone(),
            unit: lane.unit.clone(),
        });
        self.second = !self.second;
        self.playhead = Some(p.us);
        Some(p)
    }

    pub fn bounds(&self) -> Option<(i64, i64)> {
        let a = self.cursors[0].as_ref()?.point.us;
        let b = self.cursors[1].as_ref()?.point.us;
        Some((a.min(b), a.max(b)))
    }

    pub(crate) fn difference(&self) -> Option<(i128, Option<f64>)> {
        let a = self.cursors[0].as_ref()?;
        let b = self.cursors[1].as_ref()?;
        Some((
            i128::from(b.point.us) - i128::from(a.point.us),
            (a.unit == b.unit && a.point.value.is_finite() && b.point.value.is_finite())
                .then_some(b.point.value - a.point.value),
        ))
    }

    pub fn focus(&mut self, us: i64) {
        self.center = Some(us);
        self.playhead = Some(us);
    }

    pub fn ui(&mut self, ui: &mut Ui, lanes: &[Lane], range: (i64, i64)) -> Option<Point> {
        let full = range.1.saturating_sub(range.0).max(2);
        if self.span == 0 {
            self.span = full;
        }
        let mut center = self
            .center
            .unwrap_or_else(|| range.1.saturating_sub(self.span / 2));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Fit").clicked() {
                self.span = full;
                self.center = None;
                center = range.0 + full / 2;
            }
            for (label, d) in [("Pan ←", -1), ("Pan →", 1)] {
                if ui.button(label).clicked() {
                    center = center.saturating_add(d * (self.span / 4).max(1));
                    self.center = Some(center);
                }
            }
            for (label, zoom) in [("Zoom +", true), ("Zoom −", false)] {
                if ui.button(label).clicked() {
                    center = self.playhead.unwrap_or(center);
                    self.span = if zoom {
                        (self.span / 2).max(2)
                    } else {
                        self.span.saturating_mul(2).min(full)
                    };
                    self.center = Some(center);
                }
            }
            ui.label("Set");
            ui.selectable_value(&mut self.second, false, "A");
            ui.selectable_value(&mut self.second, true, "B");
            if ui.button("Clear cursors").clicked() {
                self.cursors = [None, None];
                self.second = false;
                self.playhead = None;
            }
            if let Some((time, value)) = self.difference() {
                ui.strong(format!("Δt {:+.3} ms", time as f64 / 1000.));
                if let Some(value) = value {
                    ui.strong(format!(
                        "Δ {value:+.8} {}",
                        self.cursors[0].as_ref().unwrap().unit
                    ));
                } else {
                    ui.weak("Time only");
                }
            }
        });
        let left = center.saturating_sub(self.span / 2);
        let right = left.saturating_add(self.span);
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!(
                "{} – {} s",
                format_seconds(left.into()),
                format_seconds(right.into())
            ));
            for (c, label) in self.cursors.iter().zip(["A", "B"]) {
                if let Some(c) = c {
                    if !c.point.value.is_finite() {
                        ui.label(format!(
                            "{label} event @ {} s",
                            format_seconds(c.point.us.into())
                        ));
                        continue;
                    }
                    ui.label(format!(
                        "{label}  {}  {} {} @ {} s",
                        c.name,
                        c.point.value,
                        c.unit,
                        format_seconds(c.point.us.into())
                    ));
                }
            }
        });
        let mut clicked = None;
        let height = (ui.available_height() / lanes.len().max(1) as f32 - 6.).clamp(74., 188.);
        egui::ScrollArea::vertical()
            .id_salt("plot lanes")
            .show_rows(ui, height, lanes.len(), |ui, visible| {
                for i in visible {
                    let lane = &lanes[i];
                    let (area, response) = ui.allocate_exact_size(
                        vec2(ui.available_width(), height),
                        Sense::click_and_drag(),
                    );
                    let p = ui.painter_at(area);
                    let rect = egui::Rect::from_min_max(
                        area.min + vec2(115., 21.),
                        area.max - vec2(6., 6.),
                    );
                    if !rect.is_positive() {
                        continue;
                    }
                    let points = lane.range(left, right);
                    let (lo, hi) = Lane::scale(points);
                    let color = lane
                        .color
                        .unwrap_or(crate::live::COLORS[i % crate::live::COLORS.len()]);
                    let dim = ui.visuals().weak_text_color();
                    let title = format!(
                        "{}  {}{}",
                        lane.name,
                        lane.unit,
                        if lane.reduced {
                            " · 10 ms extrema only"
                        } else {
                            ""
                        }
                    );
                    p.text(
                        area.left_top(),
                        Align2::LEFT_TOP,
                        title,
                        FontId::proportional(13.),
                        color,
                    );
                    for (y, v) in [(rect.top(), hi), (rect.bottom(), lo)] {
                        p.hline(
                            rect.x_range(),
                            y,
                            Stroke::new(1.0_f32, dim.gamma_multiply(0.3)),
                        );
                        p.text(
                            pos2(rect.left() - 5., y),
                            Align2::RIGHT_CENTER,
                            format!("{v:.6}"),
                            FontId::monospace(11.),
                            dim,
                        );
                    }
                    let x = |t: i64| {
                        rect.left()
                            + rect.width()
                                * (t.saturating_sub(left) as f64 / self.span as f64) as f32
                    };
                    let xy = |pt: &Point| {
                        pos2(
                            x(pt.us),
                            rect.bottom() - rect.height() * ((pt.value - lo) / (hi - lo)) as f32,
                        )
                    };
                    let mut line = Vec::new();
                    let draw = |line: &mut Vec<_>| {
                        if line.len() == 1 {
                            p.circle_filled(line[0], 2., color);
                        } else if !line.is_empty() {
                            p.add(egui::Shape::line(
                                std::mem::take(line),
                                Stroke::new(1.4_f32, color),
                            ));
                        }
                        line.clear();
                    };
                    let mut start = 0;
                    let mut gaps = lane.gaps.partition_point(|&t| t < left);
                    while start < points.len() {
                        let mut end = start + 1;
                        let mut min = start;
                        let mut max = start;
                        let col = x(points[start].us).floor();
                        while gaps < lane.gaps.len() && lane.gaps[gaps] <= points[start].us {
                            draw(&mut line);
                            let gx = x(lane.gaps[gaps]);
                            p.vline(gx, rect.y_range(), Stroke::new(1.0_f32, Color32::LIGHT_RED));
                            gaps += 1;
                        }
                        while end < points.len()
                            && x(points[end].us).floor() == col
                            && lane.gaps.get(gaps).is_none_or(|t| *t > points[end].us)
                        {
                            if points[end].value < points[min].value {
                                min = end;
                            }
                            if points[end].value > points[max].value {
                                max = end;
                            }
                            end += 1;
                        }
                        line.push(xy(&points[min.min(max)]));
                        if min != max {
                            line.push(xy(&points[min.max(max)]));
                        }
                        start = end;
                    }
                    draw(&mut line);
                    for (t, color) in [
                        (self.playhead, dim),
                        (self.cursors[0].as_ref().map(|c| c.point.us), Color32::WHITE),
                        (
                            self.cursors[1].as_ref().map(|c| c.point.us),
                            Color32::YELLOW,
                        ),
                    ] {
                        if let Some(t) = t.filter(|v| (left..=right).contains(v)) {
                            p.vline(x(t), rect.y_range(), Stroke::new(1.0_f32, color));
                        }
                    }
                    if response.dragged() {
                        self.center = Some(center.saturating_sub(
                            (response.drag_delta().x / rect.width() * self.span as f32) as i64,
                        ));
                    }
                    if let Some(mouse) = response.hover_pos().filter(|p| rect.contains(*p)) {
                        let us = left.saturating_add(
                            (((mouse.x - rect.left()) / rect.width()) as f64 * self.span as f64)
                                as i64,
                        );
                        if let Some(pt) =
                            lane.nearest(us).filter(|p| (left..=right).contains(&p.us))
                        {
                            p.circle_filled(xy(&pt), 3., Color32::WHITE);
                            if response.clicked() {
                                clicked = self.select(lane, pt.us);
                            }
                            response.on_hover_text(format!(
                                "{} s · {} {}",
                                format_seconds(pt.us.into()),
                                pt.value,
                                lane.unit
                            ));
                        }
                    }
                }
            });
        clicked
    }
}
