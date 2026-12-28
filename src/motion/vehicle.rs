//! Synthetic electric utility vehicle. The controls only change this model.
//! All dashboard signals are decoded from the frames in vehicle.dbc.
use crate::frame::CanFrame;
use egui::{Button, Color32, RichText, Sense, Stroke, Ui, vec2};

pub(super) struct Vehicle {
    switches: [bool; 4],
    currents: [f64; 4],
    speed: f64,
    temperature: f64,
    charge: f64,
    angle: f64,
    heading: f64,
    satellites: u8,
}

impl Default for Vehicle {
    fn default() -> Self {
        Self {
            switches: [true, true, false, true],
            currents: [0.; 4],
            speed: 10.,
            temperature: 53.,
            charge: 86.5,
            angle: 0.,
            heading: 0.,
            satellites: 12,
        }
    }
}

// Little-endian 16-bit DBC fields, signed values encoded in two's complement.
fn words(values: [f64; 4]) -> [u8; 8] {
    let mut bytes = [0; 8];
    for (pair, value) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(values) {
        *pair = (value.round() as i32 as u16).to_le_bytes();
    }
    bytes
}

impl Vehicle {
    pub(super) fn step(
        &mut self,
        t: f64,
        slow: bool,
        frames: &mut Vec<CanFrame>,
    ) -> Result<(), String> {
        const DT: f64 = 0.02;
        let [drive, lights, pump, fan] = self.switches;
        let target = if drive {
            10. + 5. * (0.53 * t).sin() + 1.7 * (1.2 * t).cos()
        } else {
            0.
        };
        let acceleration = ((target - self.speed) * 1.4).clamp(-2.8, 2.2);
        self.speed = (self.speed + acceleration * DT).max(0.);
        if self.speed < 0.02 {
            self.speed = 0.;
        }
        let rpm = self.speed * 290.;
        let torque = if drive {
            8. + 13. * acceleration + 2. * (t * 2.).sin()
        } else {
            0.
        };
        // Negative current is regenerative braking. Auxiliary loads draw from
        // the same 72 V pack and remain available with the drive disabled.
        let motor = (torque * rpm * std::f64::consts::TAU / 60. / 72.).clamp(-55., 180.);
        self.currents = [
            motor,
            if lights {
                2.4 + 0.08 * (t * 3.).sin()
            } else {
                0.
            },
            if pump { 8. + 1.4 * (t * 4.).sin() } else { 0. },
            if fan { 3.8 + 0.5 * (t * 1.4).sin() } else { 0. },
        ];
        let current = self.currents.iter().sum::<f64>() + 0.6;
        let voltage = 66. + self.charge * 0.11 - current * 0.027;
        self.charge = (self.charge - current * DT / 3600. / 1.8).clamp(0., 100.);
        let cooling = if fan { 0.033 } else { 0.012 };
        self.temperature += (motor.abs() * 0.014 - (self.temperature - 24.) * cooling) * DT;
        frames.push(CanFrame::new(
            0x200,
            &words([rpm, torque * 10., self.temperature * 10., motor * 10.]),
        )?);

        // Follow an oval test circuit, deriving position and course from the
        // same distance as the wheel speed. Coast to a stop when drive is off.
        let (s, c) = self.angle.sin_cos();
        self.angle =
            (self.angle + DT * self.speed / (150. * c).hypot(80. * s)) % std::f64::consts::TAU;
        if !slow {
            return Ok(());
        }
        let (s, c) = self.angle.sin_cos();
        self.heading = (150. * c).atan2(-80. * s).to_degrees().rem_euclid(360.);
        self.satellites = (12. + (2. * self.angle).cos() * 2.).round() as u8;
        let lat = -27.47 + 80. * c / 111_320.;
        let lon = 153.03 + 150. * s / (111_320. * (-27.47_f64).to_radians().cos());
        let mut position = [0; 8];
        position[..4].copy_from_slice(&((lat * 1e7).round() as i32).to_le_bytes());
        position[4..].copy_from_slice(&((lon * 1e7).round() as i32).to_le_bytes());
        let flags = self
            .switches
            .iter()
            .enumerate()
            .fold(0u8, |bits, (i, &on)| bits | ((on as u8) << i));
        let [_, lamp, pump, fan] = self.currents;
        frames.push(CanFrame::new(
            0x201,
            &words([
                voltage * 100.,
                current * 10.,
                self.charge * 100.,
                voltage * current / 10.,
            ]),
        )?);
        frames.push(CanFrame::new(
            0x202,
            &words([flags.into(), lamp * 100., pump * 100., fan * 100.]),
        )?);
        frames.push(CanFrame::new(0x203, &position)?);
        let mut gps = words([self.speed * 360., self.heading * 100., 370. + 40. * s, 0.]);
        gps[6] = self.satellites;
        gps[7] = 3;
        frames.push(CanFrame::new(0x204, &gps)?);
        Ok(())
    }

    pub(super) fn controls(&mut self, ui: &mut Ui, paused: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 7.;
            ui.strong("Power switches");
            for (i, name) in ["Drive", "Lights", "Pump", "Fan"].iter().enumerate() {
                let on = self.switches[i];
                let state = if on {
                    format!("{:.1} A", self.currents[i])
                } else {
                    "OFF".into()
                };
                let title = RichText::new(format!("{name}   {state}"))
                    .strong()
                    .color(if on {
                        Color32::from_rgb(99, 230, 207)
                    } else {
                        Color32::from_rgb(179, 190, 205)
                    });
                let button = Button::selectable(on, title).min_size(vec2(118., 29.));
                if ui
                    .add_enabled(!paused, button)
                    .on_hover_text(format!(
                        "Switch the demonstration {} circuit {}. No CAN transmission.",
                        name.to_lowercase(),
                        if on { "off" } else { "on" }
                    ))
                    .clicked()
                {
                    self.switches[i] = !on;
                }
            }
            ui.separator();
            let (rect, _) = ui.allocate_exact_size(vec2(62., 32.), Sense::hover());
            let pos = |angle: f64| {
                rect.center() + vec2(26. * angle.sin() as f32, -12. * angle.cos() as f32)
            };
            let painter = ui.painter();
            painter.add(egui::Shape::line(
                (0..=48)
                    .map(|i| pos(std::f64::consts::TAU * i as f64 / 48.))
                    .collect(),
                Stroke::new(2_f32, Color32::from_rgb(74, 106, 139)),
            ));
            painter.circle_filled(pos(self.angle), 4., Color32::from_rgb(81, 222, 198));
            ui.label(format!(
                "GPS   {} satellites   ·   {:.0}°",
                self.satellites, self.heading
            ));
        });
        ui.add_space(3.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_distribution_changes_the_bus_and_drive_stops_the_route() {
        let mut car = Vehicle::default();
        let read = |frames: &[CanFrame], index: usize, offset: usize| {
            let bytes = frames[index].data();
            i16::from_le_bytes([bytes[offset], bytes[offset + 1]])
        };
        let mut frames = Vec::new();
        car.step(0., true, &mut frames).unwrap();
        assert_eq!(frames[2].data()[0], 0b1011);
        assert_eq!(read(&frames, 2, 4), 0);
        let rpm = f64::from(read(&frames, 0, 0));
        let km_h = f64::from(read(&frames, 4, 0)) * 0.01;
        assert!((km_h - rpm / 290. * 3.6).abs() < 0.02);
        let moving = frames[3].data().to_vec();
        car.switches = [false, false, true, false];
        for tick in 1..=400 {
            frames.clear();
            car.step(tick as f64 * 0.02, true, &mut frames).unwrap();
        }
        assert_eq!(read(&frames, 0, 0), 0);
        assert_eq!(read(&frames, 0, 6), 0);
        assert_eq!(read(&frames, 4, 0), 0);
        assert_eq!(frames[2].data()[0], 0b0100);
        assert_eq!(read(&frames, 2, 2), 0);
        assert!(read(&frames, 2, 4) > 600);
        assert_eq!(read(&frames, 2, 6), 0);
        assert!((read(&frames, 1, 2) * 10 - read(&frames, 2, 4) - 60).abs() <= 6);
        let stopped = frames[3].data().to_vec();
        assert_ne!(moving, stopped);
        frames.clear();
        car.step(10., true, &mut frames).unwrap();
        assert_eq!(stopped, frames[3].data());
    }
}
