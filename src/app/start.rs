//! Entry points for a disconnected workspace with no running interfaces.
use super::*;
use egui::{Align, Layout, Sense, Shape, pos2};

impl App {
    pub(super) fn demonstration_active(&self) -> bool {
        self.project
            .example
            .as_ref()
            .is_some_and(|demo| demo.running())
    }

    pub(super) fn demonstration_status(&self) -> &'static str {
        if self.engine.display_paused {
            "Demonstration paused"
        } else {
            "Demonstration running"
        }
    }

    pub(super) fn demonstration_notice(&mut self, ui: &mut Ui) {
        if !self.demonstration_active() {
            return;
        }
        let amber = Color32::from_rgb(255, 192, 96);
        Frame::new()
            .fill(Color32::from_rgb(46, 39, 30))
            .stroke(egui::Stroke::new(1_f32, amber.gamma_multiply(0.65)))
            .corner_radius(7)
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(self.demonstration_status())
                            .size(18.)
                            .strong()
                            .color(amber),
                    );
                    ui.add_space(12.);
                    let stop = Button::new(
                        RichText::new("Stop demonstration")
                            .strong()
                            .color(Color32::from_rgb(35, 26, 14)),
                    )
                    .fill(amber)
                    .min_size(vec2(144., 30.));
                    if ui
                        .add(stop)
                        .on_hover_text(
                            "Clear demonstration readings and keep the dashboard layout.",
                        )
                        .clicked()
                    {
                        self.stop_demonstration();
                        ui.ctx().request_repaint();
                    }
                });
                ui.add_space(3.);
                ui.label(if cfg!(target_arch = "wasm32") {
                    "Stop the demonstration to connect a USB adapter. Pausing keeps USB disabled."
                } else {
                    "Stop the vehicle demonstration before connecting a CAN interface."
                });
            });
        ui.add_space(8.);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn two_bus_button(&mut self, ui: &mut Ui) {
        if ui
            .add_enabled(
                self.picker.is_none() && !self.engine.tx_stopping(),
                Button::new("Enable two buses"),
            )
            .clicked()
        {
            self.enable_pair();
        }
    }

    pub(super) fn start_page(&mut self, ui: &mut Ui) {
        let width = (ui.available_width() - 28.).clamp(520., 660.);
        let margin = ((ui.available_height() - 335.) * 0.4).max(4.);
        ui.add_space(margin);
        ui.vertical_centered(|ui| {
            ui.allocate_ui_with_layout(vec2(width, 0.), Layout::top_down(Align::Min), |ui| {
                self.start_contents(ui);
            });
        });
    }

    fn start_contents(&mut self, ui: &mut Ui) {
        ui.heading(RichText::new("CAN interfaces").size(22.));
        let demo_active = self.demonstration_active();
        self.demonstration_notice(ui);
        #[cfg(target_arch = "wasm32")]
        self.usb_setup(ui);
        #[cfg(not(target_arch = "wasm32"))]
        {
            ui.label(if cfg!(target_os = "linux") {
                "No active interfaces. Start a SocketCAN adapter or create a virtual CAN bus."
            } else {
                "No active interfaces. Start a CAN adapter or connect to a running canserver."
            });
            ui.add_space(3.);
            ui.horizontal(|ui| {
                if demo_active {
                    ui.disable();
                }
                if ui
                    .add(
                        Button::new(
                            RichText::new("Add interface…")
                                .strong()
                                .color(Color32::from_rgb(14, 36, 38)),
                        )
                        .fill(ACCENT),
                    )
                    .clicked()
                {
                    self.interfaces.add(ui.ctx());
                }
                self.two_bus_button(ui);
            });
        }
        ui.add_space(16.);
        if !demo_active {
            self.dashboard_examples(ui);
            ui.add_space(5.);
        }
        ui.horizontal_wrapped(|ui| {
            #[cfg(target_arch = "wasm32")]
            self.start_files(ui);
            #[cfg(not(target_arch = "wasm32"))]
            {
                if ui.button("Load workspace…").clicked() {
                    self.choose_workspace();
                }
                if ui.button("Open project…").clicked() {
                    self.choose_project();
                }
                if ui
                    .button("MF4 viewer")
                    .on_hover_text("Open MF4 or candump logs")
                    .clicked()
                {
                    self.viewer.open(ui.ctx());
                }
                if ui.button("Open DBC tool…").clicked() {
                    self.editor.open(ui.ctx());
                }
                ui.hyperlink_to("User manual", about::MANUAL);
            }
        });
    }

    fn dashboard_examples(&mut self, ui: &mut Ui) {
        Frame::new()
            .fill(BAR)
            .corner_radius(7)
            .inner_margin(18)
            .show(ui, |ui| {
                let width = ui.available_width();
                ui.set_min_width(width);
                ui.horizontal(|ui| {
                    let size = vec2(width - 196., 0.);
                    ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                        ui.heading("Explore a dashboard");
                        ui.label("Switch power circuits and watch vehicle telemetry, or open a fixed 12-second IMU snapshot.");
                        ui.add_space(3.);
                        ui.horizontal_wrapped(|ui| {
                            self.example_button(ui);
                            self.snapshot_button(ui);
                        });
                    });
                    preview(ui);
                });
            });
    }
}

fn preview(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(177., 85.), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 5., Color32::from_rgb(17, 25, 34));
    for i in 1..=10 {
        for j in 1..=5 {
            painter.circle_filled(
                rect.min + vec2(16. * i as f32, 14. * j as f32),
                1.,
                Color32::from_rgb(48, 66, 77),
            );
        }
    }
    for (color, cycles, phase) in [
        (ACCENT, 9., 0.),
        (Color32::from_rgb(248, 186, 88), 12., 1.6),
    ] {
        let points = (0..=150)
            .map(|i| {
                let u = i as f32 / 150.;
                pos2(
                    rect.left() + 11. + u * 155.,
                    rect.center().y + 23. * (cycles * u + phase).sin(),
                )
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(2_f32, color)));
    }
}
