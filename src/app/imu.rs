use super::*;
use crate::imu::Read;
use std::collections::BTreeSet;

impl App {
    pub(super) fn imu_panel(&mut self, ui: &mut Ui) {
        ui.heading("Cyder IMU · device 02");
        let Some(profile) = &mut self.project.imu else {
            ui.label("Open the IMU example project first.");
            return;
        };
        let Some(view) = self.engine.inspection() else {
            ui.colored_label(ui.visuals().warn_fg_color,"Read requests disabled. Reopen the profile with the matching examples/imu.dbc and verify its version.");
            return;
        };
        let bus = self.engine.connected().unwrap_or("Disconnected").to_owned();
        let allowed = self.engine.connected().is_some()
            && !self.engine.tx_stopping()
            && !view.busy
            && !view.uncertain
            && self.tx.active_count() == 0;
        if !allowed {
            self.imu_armed = None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Target · {bus} · extended · zero data bytes"));
            let mut armed = self.imu_armed == Some(self.engine.generation);
            if ui
                .add_enabled(allowed, egui::Checkbox::new(&mut armed, "Arm one read"))
                .changed()
            {
                self.imu_armed = armed.then_some(self.engine.generation);
            }
            for request in [Read::Product, Read::Config] {
                if ui
                    .add_enabled(
                        allowed && armed,
                        Button::new(format!("{} · {:08X}", request.name(), request.id())),
                    )
                    .clicked()
                    && let Some(generation) = self.imu_armed.take()
                    && let Err(e) = self.engine.request_imu(request, generation)
                {
                    self.engine.error(e);
                }
            }
        });
        ui.weak("Use one requester and stop cyclic TX first. Only read requests are supported. CyderVis waits 1 s after acceptance. NACK has no request ID.");
        if view.result.is_empty() {
            ui.label("Passive · waiting for observations");
        } else {
            ui.label(format!(
                "{}{}",
                view.result,
                if view.ack { " · matching ACK" } else { "" }
            ));
        }
        if view.uncertain {
            ui.colored_label(ui.visuals().warn_fg_color,"Check late traffic and reconnect before retrying. Late data can update observations only.");
        }
        if ui
            .add_enabled(
                !view.values.is_empty() && !view.busy,
                Button::new("Use observed values as baseline"),
            )
            .clicked()
        {
            profile.baseline.clone_from(&view.values);
        }
        ScrollArea::vertical().id_salt("imu fields").show(ui, |ui| {
            egui::Grid::new("imu values").striped(true).show(ui, |ui| {
                for title in ["Signal", "Expected", "Last observed", "Comparison"] {
                    ui.strong(title);
                }
                ui.end_row();
                let keys = profile
                    .baseline
                    .keys()
                    .chain(view.values.keys())
                    .collect::<BTreeSet<_>>();
                for key in keys {
                    let expected = profile.baseline.get(key);
                    let actual = view.values.get(key);
                    ui.label(key);
                    ui.monospace(expected.map_or("—", String::as_str));
                    ui.monospace(actual.map_or("—", String::as_str));
                    match (expected, actual) {
                        (Some(e), Some(a)) if e != a => {
                            ui.colored_label(ui.visuals().warn_fg_color, "Changed")
                        }
                        (Some(_), Some(_)) => ui.label("Match"),
                        (_, None) => ui.weak("No observation"),
                        _ => ui.weak("No baseline"),
                    };
                    ui.end_row();
                }
            });
        });
    }
}
