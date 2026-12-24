//! Virtualized monitor and fixed-duration signal plots.
use crate::engine::{Engine, Id};
mod timing;
use egui::{Align2, Color32, FontId, Label, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2};
use std::collections::VecDeque;

const COLORS: [Color32; 7] = [
    Color32::from_rgb(65, 210, 195),
    Color32::from_rgb(248, 186, 88),
    Color32::from_rgb(113, 171, 255),
    Color32::from_rgb(233, 123, 164),
    Color32::from_rgb(187, 152, 247),
    Color32::from_rgb(163, 210, 106),
    Color32::from_rgb(245, 142, 93),
];
enum TableAction {
    Clear(Option<Id>),
    Plot(Id, usize, String),
}

const WIDTHS: [f32; 4] = [104., 102., 112., 180.];
const WINDOW_US: u64 = 30_000_000;

// Keep the extrema in every 10 ms interval so narrow spikes remain visible.
// Even at high bus rates each series holds at most 3001 buckets.
struct Bucket {
    min: (u64, f64),
    max: (u64, f64),
}
struct Series {
    id: Id,
    signal: usize,
    name: String,
    color: Color32,
    points: VecDeque<Bucket>,
}
impl Series {
    fn push(&mut self, us: u64, value: f64) {
        if let Some(p) = self.points.back_mut()
            && p.min.0 / 10_000 == us / 10_000
        {
            if value < p.min.1 {
                p.min = (us, value);
            }
            if value > p.max.1 {
                p.max = (us, value);
            }
        } else {
            self.points.push_back(Bucket {
                min: (us, value),
                max: (us, value),
            });
        }
    }
    fn prune(&mut self, now: u64) {
        while self
            .points
            .front()
            .is_some_and(|p| p.min.0.max(p.max.0) < now.saturating_sub(WINDOW_US))
        {
            self.points.pop_front();
        }
    }
}

#[derive(Default)]
pub struct Live {
    timing: timing::Panel,
    decimal_id: bool,
    decimal_data: bool,
    period: bool,
    series: Vec<Series>,
    now: u64,
    color: usize,
    dbc_generation: u64,
    interface: String,
}

fn rate(hz: f32, period: bool) -> String {
    if !hz.is_finite() || hz <= 0. {
        return if period { "—" } else { "0" }.into();
    }
    let ms = (10000. / f64::from(hz)).round().max(1.) / 10.;
    if period {
        return format!("{ms:.1}");
    }
    let hz = 1000. / ms;
    let digits = (3. - hz.log10().floor()).clamp(0., 10.) as usize;
    if digits == 0 {
        return format!("{hz:.0}");
    }
    format!("{hz:.digits$}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

fn cell(ui: &mut Ui, width: f32, text: RichText) -> egui::Response {
    ui.add_sized(
        [width, 25.],
        Label::new(text)
            .truncate()
            .selectable(false)
            .sense(Sense::hover()),
    )
}

impl Live {
    pub fn update(&mut self, engine: &mut Engine) {
        if engine.dbc_generation != self.dbc_generation {
            self.series.clear();
            self.dbc_generation = engine.dbc_generation;
            self.now = 0;
        }
        if engine.interface() != self.interface {
            self.interface = engine.interface().to_owned();
            for s in &mut self.series {
                s.points.clear();
            }
            self.now = 0;
        }
        for frame in engine.plot_frames.drain(..) {
            let us = frame.timestamp().unwrap_or_default();
            let Some(active) = engine.parser.signals(&frame) else {
                continue;
            };
            let m = active.message;
            for s in &mut self.series {
                if s.id == Id::of(&frame)
                    && let Some(sig) = m.signals.get(s.signal)
                    && active.active(sig)
                    && let Some(value) = engine.parser.value(m, sig, frame.data())
                {
                    s.push(us, value);
                }
            }
            self.now = self.now.max(us);
        }
        if let Some(t) = engine.history.back().and_then(|f| f.timestamp()) {
            self.now = self.now.max(t);
        }
        for s in &mut self.series {
            s.prune(self.now);
        }
    }
    fn toggle(&mut self, engine: &mut Engine, id: Id, signal: usize, name: String) {
        if let Some(index) = self
            .series
            .iter()
            .position(|s| s.id == id && s.signal == signal)
        {
            self.series.remove(index);
        } else {
            let color = COLORS[self.color % COLORS.len()];
            self.color += 1;
            self.series.push(Series {
                id,
                signal,
                name,
                color,
                points: VecDeque::new(),
            });
        }
        engine.set_plotted(self.series.iter().map(|s| s.id).collect());
    }
    fn formats(&mut self, ui: &mut Ui) {
        for (title, setting, a, b) in [
            ("CAN ID", &mut self.decimal_id, "Hexadecimal", "Decimal"),
            ("Data", &mut self.decimal_data, "Hexadecimal", "Decimal"),
            ("Time", &mut self.period, "Frequency (Hz)", "Period (ms)"),
        ] {
            ui.strong(title);
            ui.radio_value(setting, false, a);
            ui.radio_value(setting, true, b);
        }
    }
    pub fn table(&mut self, ui: &mut Ui, engine: &mut Engine) {
        let mut action = None;
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut self.timing.open,
                false,
                RichText::new("Receive").strong(),
            );
            let missing = engine
                .timing
                .rows
                .keys()
                .filter(|&&id| {
                    matches!(
                        engine.timing.status(id),
                        Some(crate::timing::Status::Never | crate::timing::Status::Missing)
                    )
                })
                .count();
            let label = if missing == 0 {
                RichText::new("Timing")
            } else {
                RichText::new(format!("Timing ({missing})")).color(ui.visuals().error_fg_color)
            };
            ui.selectable_value(&mut self.timing.open, true, label);
            if ui.available_width() > 630. {
                ui.weak(format!("{} IDs", engine.rows.len()));
            }
            if engine.connected().is_some() {
                let bus = engine.health.latest.bus.unwrap_or("unknown");
                let color = if matches!(
                    bus,
                    "bus-off" | "stopped" | "error-passive" | "error-warning"
                ) {
                    ui.visuals().error_fg_color
                } else {
                    ui.visuals().weak_text_color()
                };
                ui.colored_label(color, format!("Bus {bus}"))
                    .on_hover_text(engine.health.description());
            }
            if let Some(warning) = &engine.incomplete {
                ui.colored_label(ui.visuals().error_fg_color, "Incomplete recording")
                    .on_hover_text(warning);
            } else if engine.health.lost() > 0 {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("{} dropped", engine.health.lost()),
                )
                .on_hover_text(engine.health.description());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!engine.rows.is_empty(), egui::Button::new("Clear all"))
                    .clicked()
                {
                    action = Some(TableAction::Clear(None));
                }
                ui.menu_button("Display", |ui| self.formats(ui));
                if ui
                    .button(if engine.display_paused {
                        "Resume view"
                    } else {
                        "Pause view"
                    })
                    .on_hover_text("Freeze receive, trace and plots. Recording continues.")
                    .clicked()
                {
                    engine.display_paused = !engine.display_paused;
                }
                if engine.display_paused && ui.available_width() > 95. {
                    ui.colored_label(ui.visuals().warn_fg_color, "View paused");
                }
            });
        });
        ui.add_space(5.);

        if self.timing.open {
            self.timing.ui(ui, engine);
            return;
        }

        let heading = |ui: &mut Ui, this: &mut Self| {
            ui.horizontal(|ui| {
                let heads = [
                    "Time (s)",
                    if this.period {
                        "Period (ms)"
                    } else {
                        "Frequency (Hz)"
                    },
                    "CAN ID",
                    "Message",
                    "Data / signals",
                ];
                for (index, name) in heads.iter().enumerate() {
                    cell(
                        ui,
                        WIDTHS.get(index).copied().unwrap_or(164.),
                        RichText::new(*name).strong(),
                    )
                    .interact(Sense::click())
                    .on_hover_text("Right-click for display formats")
                    .context_menu(|ui| this.formats(ui));
                }
            });
            ui.separator();
        };
        if engine.rows.is_empty() {
            heading(ui, self);
            ui.add_space((ui.available_height() * 0.42 - 30.).max(0.));
            ui.vertical_centered(|ui| {
                ui.heading(if engine.connected().is_some() {
                    "Waiting for CAN frames"
                } else {
                    "No frames received"
                });
                ui.add_space(5.);
                ui.weak(if engine.connected().is_some() {
                    "Check the bus and the active DBC filter."
                } else {
                    "Connect to a running interface below to start monitoring."
                });
            });
        } else {
            let min_width = ui.available_width();
            ScrollArea::horizontal()
                .id_salt("rx horizontal")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_min_width(min_width);
                    heading(ui, self);
                    ui.spacing_mut().item_spacing.y = 2.;
                    ScrollArea::vertical()
                        .id_salt("rx rows")
                        .auto_shrink([false, false])
                        .show_rows(ui, 25., engine.rows.len(), |ui, range| {
                            for index in range {
                                if let Some(next) = self.row(ui, engine, index, min_width) {
                                    action = Some(next);
                                }
                            }
                        });
                });
        }
        match action {
            Some(TableAction::Clear(id)) => engine.clear(id),
            Some(TableAction::Plot(id, index, name)) => self.toggle(engine, id, index, name),
            None => {}
        }
    }

    fn row(
        &self,
        ui: &mut Ui,
        engine: &Engine,
        index: usize,
        min_width: f32,
    ) -> Option<TableAction> {
        let sample = &engine.rows[index];
        let mut action = None;
        let f = &sample.frame;
        let id = Id::of(f);
        let active = engine.parser.signals(f);
        let name = active
            .as_ref()
            .map(|s| s.message.name.as_str())
            .unwrap_or(if f.is_error() {
                "Error"
            } else if f.is_rtr() {
                "Remote"
            } else {
                ""
            });
        let label = id.text(!self.decimal_id);
        let response = ui
            .push_id(id, |ui| {
                ui.horizontal(|ui| {
                    if index.is_multiple_of(2) {
                        let rect = egui::Rect::from_min_size(
                            ui.cursor().min,
                            vec2(ui.clip_rect().width().max(min_width), 25.),
                        );
                        ui.painter()
                            .rect_filled(rect, 2., Color32::from_white_alpha(6));
                    }
                    cell(
                        ui,
                        WIDTHS[0],
                        RichText::new(format!(
                            "{:.3}",
                            f.timestamp().unwrap_or_default() as f64 * 1e-6
                        ))
                        .monospace(),
                    );
                    if let Some(status) = engine.timing.status(id).filter(|status| status.stale()) {
                        cell(
                            ui,
                            WIDTHS[1],
                            RichText::new(status.label()).color(ui.visuals().warn_fg_color),
                        )
                        .on_hover_text("Stale value. See Timing for age and last measurements.");
                    } else {
                        cell(
                            ui,
                            WIDTHS[1],
                            RichText::new(rate(sample.hz, self.period)).monospace(),
                        );
                    }
                    cell(
                        ui,
                        WIDTHS[2],
                        RichText::new(&label).monospace().color(COLORS[2]),
                    );
                    cell(ui, WIDTHS[3], RichText::new(name)).on_hover_text(name);
                    if let Some(active) = &active {
                        if let Some(warning) = active.branch.warning() {
                            ui.colored_label(ui.visuals().warn_fg_color, warning);
                        }
                        let m = active.message;
                        for (i, sig) in active.iter() {
                            let color = self
                                .series
                                .iter()
                                .find(|s| s.id == id && s.signal == i)
                                .map(|s| s.color);
                            let button = egui::Button::new(
                                RichText::new(&sig.name).color(color.unwrap_or(COLORS[0])),
                            )
                            .selected(color.is_some());
                            if ui
                                .add(button)
                                .on_hover_text("Toggle this signal in Plot")
                                .clicked()
                            {
                                action = Some(TableAction::Plot(id, i, sig.name.clone()));
                            }
                            ui.monospace(engine.parser.formatted(m, sig, f.data()));
                            if !sig.unit.is_empty() {
                                ui.weak(&sig.unit);
                            }
                            ui.add_space(8.);
                        }
                    }
                    if active
                        .as_ref()
                        .is_none_or(|s| s.branch != crate::can_parser::Branch::Plain)
                    {
                        for byte in f.data() {
                            ui.monospace(if self.decimal_data {
                                format!("0d{byte:03}")
                            } else {
                                format!("0x{byte:02X}")
                            });
                        }
                    }
                })
                .response
            })
            .inner;
        response.interact(Sense::click()).context_menu(|ui| {
            if ui.button(format!("Clear {label}")).clicked() {
                action = Some(TableAction::Clear(Some(id)));
                ui.close();
            }
            if ui.button("Clear all").clicked() {
                action = Some(TableAction::Clear(None));
                ui.close();
            }
        });
        action
    }

    pub fn plot(&mut self, ui: &mut Ui, engine: &mut Engine) {
        if self.series.is_empty() {
            ui.add_space(12.);
            ui.label(
                "Select a decoded signal name in the receive table to plot its last 30 seconds.",
            );
            if engine.parser.dbc().is_none() {
                ui.weak("Load a database on the DBC tab to decode incoming frames.");
            }
            return;
        }
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, s) in self.series.iter().enumerate() {
                if ui
                    .button(
                        RichText::new(format!("{}  {}  ×", s.id.text(!self.decimal_id), s.name))
                            .color(s.color),
                    )
                    .clicked()
                {
                    remove = Some(i);
                }
            }
        });
        if let Some(i) = remove {
            self.series.remove(i);
            engine.set_plotted(self.series.iter().map(|s| s.id).collect());
        }
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let rect = egui::Rect::from_min_max(area.min + vec2(76., 12.), area.max - vec2(34., 26.));
        if rect.width() < 40. || rect.height() < 30. {
            return;
        }
        let p = ui.painter_at(area);
        let range = self
            .series
            .iter()
            .flat_map(|s| s.points.iter())
            .map(|b| b.min.1.abs().max(b.max.1.abs()))
            .fold(0., f64::max);
        let range = if range > 0. { range * 1.1 } else { 1. };
        let max = self.now as f64 / 1e6;
        let xy = |t: u64, v: f64| {
            pos2(
                rect.right() - ((max - t as f64 / 1e6) / 30.) as f32 * rect.width(),
                rect.center().y - (v / range) as f32 * rect.height() / 2.,
            )
        };
        let muted = ui.visuals().weak_text_color();
        let grid = Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color);
        for i in 0..=4 {
            let y = rect.bottom() - i as f32 * rect.height() / 4.;
            p.hline(rect.x_range(), y, grid);
            let v = range * (i as f64 - 2.) / 2.;
            let text = if !(0.1..=9999.).contains(&range) {
                format!("{v:.1e}")
            } else {
                format!("{v:.2}")
            };
            p.text(
                pos2(rect.left() - 8., y),
                Align2::RIGHT_CENTER,
                text,
                FontId::monospace(11.),
                muted,
            );
        }
        for i in 0..=6 {
            let x = rect.left() + i as f32 * rect.width() / 6.;
            p.vline(x, rect.y_range(), grid);
            p.text(
                pos2(x, rect.bottom() + 6.),
                Align2::CENTER_TOP,
                format!("{}s", 5 * i - 30),
                FontId::monospace(11.),
                muted,
            );
        }
        for s in &self.series {
            let mut line = Vec::with_capacity(s.points.len() * 2);
            for b in &s.points {
                let (a, z) = if b.min.0 <= b.max.0 {
                    (b.min, b.max)
                } else {
                    (b.max, b.min)
                };
                line.push(xy(a.0, a.1));
                if a != z {
                    line.push(xy(z.0, z.1));
                }
            }
            if let Some(&pt) = line.last() {
                p.circle_filled(pt, 2.5, s.color);
            }
            p.add(egui::Shape::line(line, Stroke::new(1.6_f32, s.color)));
        }
        if let Some(mouse) = response.hover_pos().filter(|p| rect.contains(*p)) {
            p.vline(mouse.x, rect.y_range(), Stroke::new(1.0_f32, muted));
            p.hline(rect.x_range(), mouse.y, Stroke::new(1.0_f32, muted));
            response.on_hover_text(format!(
                "{:.3} s   {:.5}",
                max - 30. * f64::from((rect.right() - mouse.x) / rect.width()),
                range * 2. * f64::from((rect.center().y - mouse.y) / rect.height())
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multiplex_plots_keep_original_signal_indices_and_leave_gaps() {
        let mut engine = Engine::new().unwrap();
        engine.load_dbc(Some("tests/multiplex.dbc".into())).unwrap();
        let mut live = Live::default();
        live.update(&mut engine);
        for (index, name) in ["Mode", "A", "B", "Common"].into_iter().enumerate() {
            live.toggle(&mut engine, Id(0x123, false), index, name.into());
        }
        for (t, mode, value) in [(0, 0, 42), (1, 1, 99), (2, 9, 77), (3, 0, 43)] {
            let mut frame =
                crate::frame::CanFrame::new(0x123, &[mode, value, 7, 0, 0, 0, 0, 0]).unwrap();
            frame.set_timestamp(Some(t * 10_000));
            engine.plot_frames.push_back(frame);
        }
        live.update(&mut engine);
        let samples = |i: usize| {
            live.series[i]
                .points
                .iter()
                .map(|b| b.min)
                .collect::<Vec<_>>()
        };
        assert_eq!(samples(0).len(), 4);
        assert_eq!(samples(1), [(0, 42.), (30_000, 43.)]);
        assert_eq!(samples(2), [(10_000, 99.)]);
        assert_eq!(samples(3).len(), 4);
    }

    #[test]
    fn display_formats() {
        assert_eq!(rate(100., false), "100");
        assert_eq!(rate(100., true), "10.0");
        assert_eq!(rate(0., true), "—");
        assert_eq!(Id(0x32, true).text(true), "0x00000032");
        assert_eq!(Id(0x32, false).text(false), "0d0050");
    }
    #[test]
    fn plot_keeps_peaks_and_bounds_long_sessions() {
        let mut series = Series {
            id: Id(1, false),
            signal: 0,
            name: String::new(),
            color: COLORS[0],
            points: VecDeque::new(),
        };
        for i in 0..=180_000 {
            let us = i * 10_000;
            series.push(us, 0.0);
            series.push(us + 1, 100.);
            series.push(us + 2, -10.);
            series.prune(us + 2);
        }
        assert_eq!(series.points.len(), 3001);
        assert_eq!(series.points[0].min.1, -10.);
        assert_eq!(series.points[0].max.1, 100.);
    }
}
