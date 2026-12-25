//! Raw bit proposals are independent of display formatting and never mutate frames.
use crate::{
    can_parser::raw_bits,
    dbc_tool::Editor,
    engine::Id,
    frame::CanFrame,
    history::{Entry, Rows},
    lanes::{Lane, Point, View},
    popup::Popup,
};
use can_dbc::ByteOrder;
use egui::{Context, Ui, mutex::Mutex};
use std::{collections::VecDeque, sync::Arc};

#[derive(Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub start: u64,
    pub width: u64,
    pub little: bool,
    pub signed: bool,
    pub factor: f64,
    pub offset: f64,
    pub unit: String,
}

impl Default for Field {
    fn default() -> Self {
        Self {
            name: "Measured".into(),
            start: 0,
            width: 8,
            little: true,
            signed: false,
            factor: 1.,
            offset: 0.,
            unit: String::new(),
        }
    }
}
impl Field {
    fn linear(&self, bit: u64) -> u64 {
        if self.little { bit } else { bit ^ 7 }
    }
    fn bits(&self) -> impl Iterator<Item = u64> + '_ {
        (0..self.width.min(64)).map(|i| self.linear(self.linear(self.start).saturating_add(i)))
    }
    fn pick(&mut self, from: u64, to: u64) -> Result<(), String> {
        let a = self.linear(from);
        let b = self.linear(to);
        let width = a.abs_diff(b) + 1;
        if width > 64 {
            return Err("Select at most 64 bits.".into());
        }
        self.start = self.linear(a.min(b));
        self.width = width;
        Ok(())
    }
    pub fn value(&self, data: &[u8]) -> Result<f64, String> {
        if !(1..=64).contains(&self.width)
            || self.start >= 512
            || !self.offset.is_finite()
            || !self.factor.is_finite()
            || self.factor == 0.
        {
            return Err("Choose 1–64 bits, a finite non-zero factor and a finite offset.".into());
        }
        let order = if self.little {
            ByteOrder::LittleEndian
        } else {
            ByteOrder::BigEndian
        };
        let bits = raw_bits(data, self.start, self.width, order)
            .ok_or_else(|| format!("Field exceeds this {}-byte payload.", data.len()))?;
        let x = if self.signed {
            let shift = 64 - self.width;
            ((bits << shift) as i64 >> shift) as f64
        } else {
            bits as f64
        };
        let value = x * self.factor + self.offset;
        value
            .is_finite()
            .then_some(value)
            .ok_or_else(|| "Scaled value is out of range.".into())
    }
}

pub struct Input {
    pub id: Id,
    pub bus: String,
    pub fd: bool,
    pub selected: Vec<u8>,
    pub samples: VecDeque<(i64, Vec<u8>)>,
    live: Option<(u64, u64)>,
}
impl Input {
    pub fn new(frame: &CanFrame, bus: String) -> Result<Self, String> {
        if frame.is_rtr()
            || frame.is_error()
            || frame.meta.event.attempt()
            || frame.data().is_empty()
        {
            return Err("Select a data frame with a payload.".into());
        }
        Ok(Self {
            id: Id::of(frame),
            bus,
            fd: frame.fd_flags.is_some(),
            selected: frame.data().to_vec(),
            samples: VecDeque::new(),
            live: None,
        })
    }
    pub fn accepts(&self, frame: &CanFrame) -> bool {
        Id::of(frame) == self.id
            && frame.fd_flags.is_some() == self.fd
            && !frame.is_rtr()
            && !frame.is_error()
            && !frame.meta.event.attempt()
    }
    pub fn live(entry: &Entry, generation: u64) -> Result<Self, String> {
        let mut input = Self::new(entry, entry.bus.to_string())?;
        input.live = Some((generation, 0));
        Ok(input)
    }
    fn update(&mut self, history: &Rows, generation: u64) -> bool {
        let Some((session, mut last)) = self.live else {
            return false;
        };
        if session != generation {
            self.live = None;
            return false;
        }
        let mut changed = false;
        let from = history.partition_point(|e| e.number <= last);
        for entry in history.iter().skip(from) {
            last = entry.number;
            if entry.bus.as_ref() == self.bus && self.accepts(entry) {
                if self.samples.len() == 8192 {
                    self.samples.pop_front();
                }
                self.samples.push_back((
                    entry.timestamp().unwrap_or_default() as i64,
                    entry.data().to_vec(),
                ));
                changed = true;
            }
        }
        self.live = Some((generation, last));
        changed
    }
    fn mask(&self) -> Vec<u8> {
        let mut noisy = vec![0; self.selected.len()];
        for (_, sample) in &self.samples {
            for ((mask, &original), &byte) in noisy.iter_mut().zip(&self.selected).zip(sample) {
                *mask |= original ^ byte;
            }
        }
        noisy
    }
    fn lane(&self, field: &Field) -> Lane {
        let mut lane = Lane {
            name: field.name.clone(),
            unit: field.unit.clone(),
            ..Default::default()
        };
        for (i, (us, data)) in self.samples.iter().enumerate() {
            match field.value(data) {
                Ok(value) => lane.points.push(Point {
                    us: *us,
                    value,
                    source: Some(i as u64),
                }),
                Err(_) => lane.gaps.push(*us),
            }
        }
        lane.finish();
        lane
    }
}

const WINDOW: Popup = Popup::new("raw-field", [860., 670.], [590., 450.]);
#[derive(Default)]
pub struct Probe {
    state: Arc<Mutex<Option<Panel>>>,
}
struct Panel {
    input: Input,
    field: Field,
    anchor: Option<u64>,
    noisy: Vec<u8>,
    lane: Lane,
    view: View,
    notice: String,
}
impl Probe {
    pub fn open(&mut self, ctx: &Context, input: Input) {
        let field = Field::default();
        let lane = input.lane(&field);
        let mut state = self.state.lock();
        if state.is_some() {
            WINDOW.focus(ctx);
        }
        *state = Some(Panel {
            input,
            field,
            lane,
            anchor: None,
            noisy: Vec::new(),
            view: View::default(),
            notice: String::new(),
        });
    }
    pub fn show(&mut self, ctx: &Context, rows: &Rows, generation: u64, editor: &Editor) {
        {
            let mut state = self.state.lock();
            let Some(panel) = state.as_mut() else { return };
            if panel.input.update(rows, generation) {
                panel.lane = panel.input.lane(&panel.field);
                ctx.request_repaint_of(WINDOW.id());
            }
        }
        let editor = editor.clone();
        let shared = self.state.clone();
        WINDOW.show(ctx, "Raw signal preview", move |ui, close| {
            let mut state = shared.lock();
            if close {
                state.take();
                return false;
            }
            let Some(panel) = state.as_mut() else {
                return false;
            };
            panel.ui(ui, &editor);
            true
        });
    }
}
impl Panel {
    fn ui(&mut self, ui: &mut Ui, editor: &Editor) {
        let input = &self.input;
        let field = &mut self.field;
        let old = field.clone();
        ui.heading(format!(
            "{} · {} · {} samples · {}",
            input.bus,
            input.id.text(true),
            input.samples.len(),
            if input.live.is_some() {
                "live trace"
            } else {
                "snapshot"
            }
        ));
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_value(&mut field.little, true, "Intel")
                .changed()
                | ui.selectable_value(&mut field.little, false, "Motorola")
                    .changed()
            {
                self.anchor = None;
            }
            ui.checkbox(&mut field.signed, "Signed");
            ui.label("Start");
            ui.add(egui::DragValue::new(&mut field.start).range(0..=511));
            ui.label("Width");
            ui.add(egui::DragValue::new(&mut field.width).range(1..=64));
            if ui.button("Learn noise").clicked() {
                self.noisy = input.mask();
            }
            if ui.button("Clear mask").clicked() {
                self.noisy.clear();
            }
        });
        ui.weak(if self.anchor.is_some(){"Select the other endpoint."}else{"Click both endpoints. Each cell shows DBC bit number and value. Dimmed bits varied in the learned samples."});
        let positions = field.bits().collect::<Vec<_>>();
        let mut picked = None;
        egui::ScrollArea::vertical()
            .max_height(166.)
            .show(ui, |ui| {
                egui::Grid::new("raw bit grid")
                    .spacing([4., 2.])
                    .show(ui, |ui| {
                        for (byte, &value) in input.selected.iter().enumerate() {
                            ui.monospace(format!("B{byte} {value:02X}"));
                            for b in (0..8).rev() {
                                let bit = (byte * 8 + b) as u64;
                                let mut text =
                                    egui::RichText::new(format!("{bit:02} {}", value >> b & 1))
                                        .monospace();
                                if self.noisy.get(byte).is_some_and(|x| x & (1 << b) != 0) {
                                    text = text.weak();
                                }
                                if ui
                                    .selectable_label(positions.contains(&bit), text)
                                    .clicked()
                                {
                                    picked = Some(bit);
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some(bit) = picked {
            if let Some(from) = self.anchor.take() {
                if let Err(e) = field.pick(from, bit) {
                    self.notice = e;
                }
            } else {
                field.start = bit;
                field.width = 1;
                self.anchor = Some(bit);
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut field.name).desired_width(124.));
            ui.label("Factor");
            ui.add(
                egui::DragValue::new(&mut field.factor)
                    .speed(0.001)
                    .max_decimals(12),
            );
            ui.label("Offset");
            ui.add(
                egui::DragValue::new(&mut field.offset)
                    .speed(0.01)
                    .max_decimals(12),
            );
            ui.label("Unit");
            ui.add(egui::TextEdit::singleline(&mut field.unit).desired_width(70.));
        });
        if *field != old {
            self.lane = input.lane(field);
            self.notice.clear();
        }
        let value = field.value(&input.selected);
        ui.horizontal_wrapped(|ui| {
            match &value {
                Ok(v) => {
                    ui.strong(format!("Selected · {v} {}", field.unit));
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            }
            if input.samples.len() != self.lane.points.len() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!(
                        "{} short or invalid samples",
                        input.samples.len() - self.lane.points.len()
                    ),
                );
            }
            if ui
                .add_enabled(value.is_ok(), egui::Button::new("Add to DBC editor…"))
                .clicked()
            {
                self.notice = editor
                    .promote(ui.ctx(), input.id, input.selected.len(), field)
                    .map_or_else(
                        |e| e,
                        |()| "Review the draft in the DBC editor and choose Save as…".into(),
                    );
            }
        });
        ui.weak("Adds an unsaved draft to the editor database. Open a destination there first, or use a new database.");
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        if let (Some(a), Some(b)) = (self.lane.points.first(), self.lane.points.last()) {
            let _ = self.view.ui(
                ui,
                std::slice::from_ref(&self.lane),
                (a.us, b.us.max(a.us.saturating_add(1))),
            );
        } else {
            ui.label("No valid plot samples.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;

    #[test]
    fn probe_cross_byte_golden_vectors_in_both_orders() {
        for (little, start, end, positive, negative) in [
            (true, 4, 15, [0x30, 0x12], [0xc0, 0xab]),
            (false, 7, 12, [0x12, 0x30], [0xab, 0xc0]),
        ] {
            let mut f = Field {
                little,
                factor: 0.5,
                offset: -10.,
                ..Default::default()
            };
            f.pick(end, start).unwrap();
            assert_eq!(f.start, start);
            assert_eq!(f.width, 12);
            let bits: Vec<_> = f.bits().collect();
            assert_eq!(
                bits,
                if little {
                    (4..=15).collect::<Vec<_>>()
                } else {
                    vec![7, 6, 5, 4, 3, 2, 1, 0, 15, 14, 13, 12]
                }
            );
            assert_eq!(f.value(&negative).unwrap(), 1364.);
            f.signed = true;
            assert_eq!(f.value(&positive).unwrap(), 135.5);
            assert_eq!(f.value(&negative).unwrap(), -684.);
            assert!(f.value(&negative[..1]).is_err());
            assert!(f.pick(0, 80).is_err());
            f.start = 511;
            assert!(f.value(&[0; 64]).is_err());
        }
    }

    #[test]
    fn probe_live_noise_mask_is_visual_only_and_short_frames_are_gaps() {
        let mut rows = History::default();
        let make = |n, data: &[u8]| {
            let mut frame = CanFrame::new(0x101, data).unwrap();
            frame.set_timestamp(Some(n));
            frame
        };
        rows.push("a", make(1, &[0xc0, 0xab]));
        let mut input = Input::live(&rows[0], 1).unwrap();
        assert!(input.update(&rows, 1));
        rows.push("b", make(2, &[1, 1]));
        rows.push("a", CanFrame::new_eff(0x101, &[0, 0]).unwrap());
        rows.push("a", make(3, &[0x30, 0x12]));
        rows.push("a", make(4, &[0x30]));
        assert!(input.update(&rows, 1));
        assert!(!input.update(&rows, 1));
        let f = Field {
            start: 4,
            width: 12,
            signed: true,
            factor: 0.5,
            offset: -10.,
            ..Default::default()
        };
        let before = input.lane(&f);
        let mut mask = input.mask();
        assert_eq!(mask, [0xf0, 0xb9]);
        mask.clear();
        let after = input.lane(&f);
        assert_eq!(before.points, after.points);
        assert_eq!(after.gaps, [4]);
        assert_eq!(
            after.points.iter().map(|p| p.value).collect::<Vec<_>>(),
            [-684., 135.5]
        );
        assert_eq!(rows[0].data(), [0xc0, 0xab]);
        assert_eq!(input.selected, rows[0].data());
        rows.push("a", make(5, &[0, 1]));
        assert!(!input.update(&rows, 2));
    }
}
