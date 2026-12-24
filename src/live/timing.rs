use crate::{
    engine::{Engine, Id},
    timing::{Rule, Status},
};
use egui::{DragValue, ScrollArea, Ui};

pub(super) struct Panel {
    pub open: bool,
    id: String,
    extended: bool,
    rule: Rule,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            open: false,
            id: String::new(),
            extended: false,
            rule: Rule {
                period_ms: 10,
                timeout_ms: 30,
                grace_ms: 100,
            },
        }
    }
}

impl Panel {
    fn apply(&self, engine: &mut Engine, setting: Option<Option<Rule>>) {
        let text = self.id.trim();
        let id = u32::from_str_radix(text.trim_start_matches("0x").trim_start_matches("0X"), 16);
        match id {
            Ok(n) => {
                if let Err(error) = engine.set_timing(Id(n, self.extended), setting) {
                    engine.error(error);
                }
            }
            Err(_) => engine.error("Enter a hexadecimal CAN ID."),
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, engine: &mut Engine) {
        let connected = engine.timing.connected;
        ui.horizontal_wrapped(|ui| {
            ui.strong(if connected {
                engine.interface()
            } else {
                "Disconnected"
            });
            ui.weak("All received data IDs · times in ms · click an ID to edit");
        });
        ui.add_enabled_ui(connected, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.id)
                        .hint_text("ID (hex)")
                        .desired_width(80.),
                );
                ui.checkbox(&mut self.extended, "EXT");
                for (name, value) in [
                    ("Period", &mut self.rule.period_ms),
                    ("Timeout", &mut self.rule.timeout_ms),
                    ("Grace", &mut self.rule.grace_ms),
                ] {
                    ui.label(name);
                    ui.add(DragValue::new(value).range(0..=86_400_000));
                }
                if ui.button("Set").clicked() {
                    self.apply(engine, Some(Some(self.rule)));
                }
                if ui.button("Event-driven").clicked() {
                    self.apply(engine, Some(None));
                }
                if ui.button("Use DBC").clicked() {
                    self.apply(engine, None);
                }
            });
        });
        let snapshot = &engine.timing;
        let now = snapshot.now;
        if let Some(latest) = snapshot.events.back() {
            ui.menu_button(
                format!(
                    "Events · {:.3} s · {} {:?}",
                    latest.at as f64 / 1e6,
                    latest.id.text(true),
                    latest.change
                ),
                |ui| {
                    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                        for event in snapshot.events.iter().rev() {
                            ui.monospace(format!(
                                "{:.6} s   {}   {:?}",
                                event.at as f64 / 1e6,
                                event.id.text(true),
                                event.change
                            ));
                        }
                    });
                },
            );
        }
        ScrollArea::both()
            .id_salt("timing measurements")
            .show(ui, |ui| {
                egui::Grid::new("timing grid").striped(true).show(ui, |ui| {
                    for title in [
                        "CAN ID",
                        "Status",
                        "Age",
                        "Period",
                        "Timeout",
                        "Grace",
                        "Arrivals",
                        "Min",
                        "Mean",
                        "Max",
                        "Worst gap",
                        "Jitter",
                    ] {
                        ui.strong(title);
                    }
                    ui.end_row();
                    for (&id, s) in &snapshot.rows {
                        if ui.link(id.text(true)).clicked() {
                            self.id = format!("{:X}", id.0);
                            self.extended = id.1;
                            if let Some(rule) = s.rule {
                                self.rule = rule;
                            }
                        }
                        let status = snapshot.status(id).unwrap();
                        let color = match status {
                            Status::Missing | Status::Never => ui.visuals().error_fg_color,
                            Status::Gap | Status::Late => ui.visuals().warn_fg_color,
                            _ => ui.visuals().text_color(),
                        };
                        ui.colored_label(color, status.label());
                        if connected {
                            ui.monospace(format!("{:.2}", s.age(now) as f64 / 1000.));
                        } else {
                            ui.weak("—");
                        }
                        if let Some(rule) = s.rule {
                            for n in [rule.period_ms, rule.timeout_ms, rule.grace_ms] {
                                ui.monospace(n.to_string());
                            }
                        } else {
                            for _ in 0..3 {
                                ui.weak("—");
                            }
                        }
                        ui.monospace(s.count.to_string()).on_hover_text(format!(
                            "{} classic · {} FD",
                            s.count - s.fd_count,
                            s.fd_count
                        ));
                        for value in [s.min as f64, s.mean, s.max as f64] {
                            if s.intervals > 0 {
                                ui.monospace(format!("{:.3}", value / 1000.));
                            } else {
                                ui.weak("—");
                            }
                        }
                        if s.last.is_some() {
                            ui.monospace(format!("{:.3}", s.max.max(s.age(now)) as f64 / 1000.));
                        } else {
                            ui.weak("—");
                        }
                        if s.intervals > 0 {
                            ui.monospace(format!("{:.3}", s.jitter() / 1000.));
                        } else {
                            ui.weak("—");
                        }
                        ui.end_row();
                    }
                });
            });
    }
}
