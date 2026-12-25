//! Editable fields live separately from the last valid DBC. In particular,
//! typing a minus sign, decimal point or partial hex ID must not lose input.
use super::{Document, Message, Result, Signal, ValueLabel};
use egui::{DragValue, Grid, TextEdit, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Selection {
    Database,
    Message(usize),
    Signal(usize, usize),
}

impl Selection {
    pub fn message(self) -> Option<usize> {
        match self {
            Self::Database => None,
            Self::Message(index) | Self::Signal(index, _) => Some(index),
        }
    }
}

pub(super) enum Form {
    Database {
        version: String,
        nodes: String,
    },
    Message {
        index: usize,
        id: String,
        draft: Message,
    },
    Signal {
        parent: usize,
        index: usize,
        draft: Box<Signal>,
        scaling: [String; 4],
        receivers: String,
    },
}

const SCALE: [&str; 4] = ["Factor", "Offset", "Minimum", "Maximum"];

fn names(input: &str) -> Vec<String> {
    input
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

fn can_id(input: &str) -> Result<u32> {
    let input = input.trim();
    let (digits, base) = input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"))
        .map_or((input, 10), |hex| (hex, 16));
    u32::from_str_radix(digits, base)
        .ok()
        .filter(|_| !digits.starts_with('+'))
        .ok_or_else(|| "Enter a decimal CAN ID or hexadecimal ID starting with 0x.".into())
}

impl Form {
    pub fn load(doc: &Document, selection: Selection) -> Self {
        match selection {
            Selection::Database => Self::Database {
                version: doc.version.clone(),
                nodes: doc.nodes.join(", "),
            },
            Selection::Message(index) => {
                let draft = doc.messages[index].clone();
                Self::Message {
                    index,
                    id: format!("0x{:X}", draft.id),
                    draft,
                }
            }
            Selection::Signal(parent, index) => {
                let draft = doc.messages[parent].signals[index].clone();
                Self::Signal {
                    parent,
                    index,
                    scaling: [draft.factor, draft.offset, draft.min, draft.max]
                        .map(|v| v.to_string()),
                    receivers: draft.receivers.join(", "),
                    draft: Box::new(draft),
                }
            }
        }
    }

    pub fn selection(&self) -> Selection {
        match self {
            Self::Database { .. } => Selection::Database,
            Self::Message { index, .. } => Selection::Message(*index),
            Self::Signal { parent, index, .. } => Selection::Signal(*parent, *index),
        }
    }

    pub fn apply(&self, doc: &mut Document) -> Result<()> {
        match self {
            Self::Database { version, nodes } => {
                doc.version.clone_from(version);
                doc.nodes = names(nodes);
            }
            Self::Message { index, id, draft } => {
                let mut message = draft.clone();
                message.id = can_id(id)?;
                message.name = message.name.trim().to_owned();
                message.transmitter = message.transmitter.trim().to_owned();
                doc.messages[*index] = message;
            }
            Self::Signal {
                parent,
                index,
                draft,
                scaling,
                receivers,
            } => {
                let mut signal = draft.as_ref().clone();
                signal.name = signal.name.trim().to_owned();
                signal.multiplex = signal.multiplex.trim().to_owned();
                signal.receivers = names(receivers);
                let fields = [
                    &mut signal.factor,
                    &mut signal.offset,
                    &mut signal.min,
                    &mut signal.max,
                ];
                for ((field, name), input) in fields.into_iter().zip(SCALE).zip(scaling) {
                    *field = input
                        .trim()
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| format!("{name} must be a finite number."))?;
                }
                for value in &mut signal.values {
                    value.value = value.value.trim().to_owned();
                }
                doc.messages[*parent].signals[*index] = signal;
            }
        }
        Ok(())
    }

    pub fn show(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let width = (ui.available_width() - 155.0).clamp(190.0, 510.0);
        ui.spacing_mut().text_edit_width = width;
        let grid = Grid::new("definition").num_columns(2).spacing([12.0, 7.0]);
        match self {
            Self::Database { version, nodes } => {
                ui.heading("Database / Nodes");
                grid.show(ui, |ui| {
                    changed |= input(ui, "Version", version);
                    changed |= input(ui, "Nodes", nodes);
                });
                ui.weak("Separate node names with commas or spaces. Use Vector__XXX for an unspecified node.");
                ui.add_space(12.0);
                ui.label("Add a message or select an existing message or signal to edit it.");
                ui.label("Edit additional attributes and global value tables in Raw DBC.");
            }
            Self::Message { id, draft, .. } => {
                ui.heading("Message");
                grid.show(ui, |ui| {
                    changed |= input(ui, "Name", &mut draft.name);
                    changed |= input(ui, "CAN ID", id);
                    ui.label("Frame format");
                    changed |= ui
                        .checkbox(&mut draft.extended, "Extended ID (29-bit)")
                        .changed();
                    ui.end_row();
                    ui.label("Payload");
                    changed |= ui
                        .add(
                            DragValue::new(&mut draft.size)
                                .range(0..=64)
                                .suffix(" bytes"),
                        )
                        .changed();
                    ui.end_row();
                    changed |= input(ui, "Transmitter", &mut draft.transmitter);
                });
                if draft.size > 8 {
                    if let Some(dlc) = crate::frame::CanFrame::LENGTHS
                        .iter()
                        .position(|&len| len as u64 == draft.size)
                    {
                        ui.label(format!("CAN FD · DLC {dlc}"));
                    } else {
                        ui.colored_label(ui.visuals().warn_fg_color,"No exact CAN FD DLC. Use 12, 16, 20, 24, 32, 48 or 64 wire bytes for transmission.");
                    }
                }
                ui.weak("Enter the CAN ID in decimal or hexadecimal (0x…). The extended flag is stored separately.");
                changed |= comment(ui, &mut draft.comment);
            }
            Self::Signal {
                draft,
                scaling,
                receivers,
                ..
            } => {
                ui.heading("Signal");
                grid.show(ui, |ui| {
                    changed |= input(ui, "Name", &mut draft.name);
                    ui.label("Start bit");
                    changed |= ui
                        .add(DragValue::new(&mut draft.start_bit).range(0..=511))
                        .changed();
                    ui.end_row();
                    ui.label("Length");
                    changed |= ui
                        .add(
                            DragValue::new(&mut draft.size)
                                .range(1..=64)
                                .suffix(" bits"),
                        )
                        .changed();
                    ui.end_row();
                    ui.label("Byte order");
                    ui.horizontal(|ui| {
                        changed |= ui
                            .selectable_value(&mut draft.little_endian, true, "Intel (LE)")
                            .on_hover_text("Start at the least significant bit.")
                            .changed();
                        changed |= ui
                            .selectable_value(&mut draft.little_endian, false, "Motorola (BE)")
                            .on_hover_text(
                                "Start at the most significant bit and use DBC sawtooth numbering.",
                            )
                            .changed();
                    });
                    ui.end_row();
                    ui.label("Value type");
                    ui.horizontal(|ui| {
                        for kind in ["integer", "float32", "float64"] {
                            if ui
                                .selectable_value(&mut draft.value_type, kind.to_owned(), kind)
                                .changed()
                            {
                                match kind {
                                    "float32" => draft.size = 32,
                                    "float64" => draft.size = 64,
                                    _ => {}
                                }
                                changed = true;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Sign");
                    changed |= ui.checkbox(&mut draft.signed, "Signed value").changed();
                    ui.end_row();
                    for (name, field) in SCALE.into_iter().zip(scaling) {
                        changed |= input(ui, name, field);
                    }
                    changed |= input(ui, "Unit", &mut draft.unit);
                    changed |= input(ui, "Receivers", receivers);
                    changed |= input(ui, "Multiplexing", &mut draft.multiplex);
                });
                ui.weak("Physical value = raw × factor + offset. Leave multiplexing blank for always present, use M for a selector, m0 for a branch or m1M for a nested selector.");
                changed |= comment(ui, &mut draft.comment);
                changed |= labels(ui, &mut draft.values);
            }
        }
        changed
    }
}

fn input(ui: &mut Ui, name: &str, value: &mut String) -> bool {
    let label = ui.label(name);
    let changed = ui
        .text_edit_singleline(value)
        .labelled_by(label.id)
        .changed();
    ui.end_row();
    changed
}

fn comment(ui: &mut Ui, value: &mut String) -> bool {
    let label = ui.label("Comment");
    ui.add(
        TextEdit::multiline(value)
            .desired_width(f32::INFINITY)
            .desired_rows(3),
    )
    .labelled_by(label.id)
    .changed()
}

fn labels(ui: &mut Ui, values: &mut Vec<ValueLabel>) -> bool {
    let mut changed = false;
    let mut remove = None;
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong("Value labels");
        if ui.button("+ Value label").clicked() {
            let taken: std::collections::HashSet<_> = values
                .iter()
                .filter_map(|v| v.value.trim().parse::<usize>().ok())
                .collect();
            let key = (0..).find(|id| !taken.contains(id)).unwrap();
            values.push(ValueLabel {
                value: key.to_string(),
                label: String::new(),
            });
            changed = true;
        }
    });
    if !values.is_empty() {
        let width = (ui.available_width() - 225.0).max(100.0);
        Grid::new("value_labels").num_columns(3).show(ui, |ui| {
            ui.label("Raw integer");
            ui.label("Meaning");
            ui.end_row();
            for (index, value) in values.iter_mut().enumerate() {
                changed |= ui
                    .add(TextEdit::singleline(&mut value.value).desired_width(120.0))
                    .changed();
                changed |= ui
                    .add(TextEdit::singleline(&mut value.label).desired_width(width))
                    .changed();
                if ui.small_button("Remove").clicked() {
                    remove = Some(index);
                }
                ui.end_row();
            }
        });
    }
    if let Some(index) = remove {
        values.remove(index);
        changed = true;
    }
    changed
}
