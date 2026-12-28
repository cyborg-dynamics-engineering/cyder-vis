//! Transmission rows hold the draft values. Only a validated immutable frame
//! and its period cross the boundary to the CAN scheduler.
use crate::frame::Classic as CanFrame;
use crate::{
    can_parser::CanParser,
    command::Command,
    dbc_transmit::{self, MessageDefinition},
    engine::Engine,
    popup::Popup,
};
use egui::{Button, Context, Id, Key, TextEdit, Ui, mutex::Mutex};
use std::{sync::Arc, time::Duration};

const CHOOSER: Popup = Popup::new("tx-choose", [520., 400.], [320., 175.]);
const CALCULATOR: Popup = Popup::new("float32", [370., 185.], [315., 165.]);

fn bytes(input: &str) -> Result<Vec<u8>, String> {
    let mut text: String = input.split_whitespace().collect();
    if text.len() > 16 || !text.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Enter up to eight bytes of hexadecimal data.".into());
    }
    if text.len() % 2 == 1 {
        text.insert(0, '0');
    }
    Ok((0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect())
}

fn hex(data: &[u8]) -> String {
    data.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn float_bytes(input: &str, big: bool) -> Option<String> {
    let value = input.trim().parse::<f32>().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some(hex(&if big {
        value.to_be_bytes()
    } else {
        value.to_le_bytes()
    }))
}

struct Row {
    key: u64,
    id: String,
    ext: bool,
    period: String,
    data: String,
    definition: Option<MessageDefinition>,
    fields: Vec<String>,
    obsolete: bool,
    scheduled: Option<u64>,
}

impl Row {
    fn new(key: u64, definition: Option<MessageDefinition>) -> Self {
        let mut row = Self {
            key,
            id: "0".into(),
            ext: false,
            period: "0".into(),
            data: String::new(),
            definition,
            fields: Vec::new(),
            obsolete: false,
            scheduled: None,
        };
        if let Some(m) = &row.definition {
            row.id = format!("{:X}", m.id);
            row.ext = m.extended;
            row.fields = m.signals.iter().map(|s| s.initial.clone()).collect();
        }
        row
    }
    fn encode(&self, parser: &CanParser) -> Result<(CanFrame, u64), String> {
        if self.obsolete {
            return Err("The DBC changed. Delete this row and add it again.".into());
        }
        let period = self
            .period
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|p| *p <= 9999)
            .ok_or("Cycle time must be 0 to 9999 ms.")?;
        let text = self.id.trim();
        let id = u32::from_str_radix(
            text.strip_prefix("0x")
                .or_else(|| text.strip_prefix("0X"))
                .unwrap_or(text),
            16,
        )
        .map_err(|_| "Enter a hexadecimal CAN ID.")?;
        if id > if self.ext { 0x1fff_ffff } else { 0x7ff } {
            return Err("CAN ID exceeds the selected format.".into());
        }
        let data = if self.definition.is_some() {
            dbc_transmit::encode(
                parser.dbc().ok_or("Load a DBC first.")?,
                id,
                self.ext,
                &self.fields,
            )?
        } else {
            bytes(&self.data)?
        };
        let frame = if self.ext {
            CanFrame::new_eff(id, &data)
        } else {
            CanFrame::new(id, &data)
        }
        .map_err(|e| format!("Invalid CAN frame: {e:?}"))?;
        Ok((frame, period))
    }
    fn start(&mut self, engine: &Engine) -> Result<(), String> {
        let (frame, ms) = self.encode(&engine.parser)?;
        if ms == 0 {
            return engine.send(Command::Send(frame));
        }
        engine.send(Command::Schedule {
            key: self.key,
            frame,
            period: Duration::from_millis(ms),
        })?;
        self.scheduled = Some(engine.generation);
        Ok(())
    }
    fn stop(&mut self, engine: &Engine) {
        if self.scheduled.take() == Some(engine.generation) {
            let _ = engine.send(Command::Cancel(self.key));
        }
    }
}

// Saved drafts intentionally have no scheduler key or active state.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Template {
    pub id: String,
    pub extended: bool,
    pub period: String,
    pub data: String,
    pub message: Option<String>,
    pub fields: Vec<String>,
    pub obsolete: bool,
}

impl Transmit {
    pub fn templates(&self) -> Vec<Template> {
        self.rows
            .iter()
            .map(|r| Template {
                id: r.id.clone(),
                extended: r.ext,
                period: r.period.clone(),
                data: r.data.clone(),
                message: r.definition.as_ref().map(|d| d.name.clone()),
                fields: r.fields.clone(),
                obsolete: r.obsolete,
            })
            .collect()
    }
    pub fn restore(
        engine: &mut Engine,
        drafts: Vec<Template>,
        changed: bool,
    ) -> Result<Self, String> {
        if drafts.len() > 4096 {
            return Err("At most 4096 transmit templates can be opened.".into());
        }
        let mut tx = Self::default();
        tx.tick(engine);
        for draft in drafts {
            let obsolete = draft.obsolete || changed && draft.message.is_some();
            let definition = if let Some(name) = draft.message {
                let id = u32::from_str_radix(draft.id.trim().trim_start_matches("0x"), 16)
                    .map_err(|_| format!("Invalid TX identifier for {name}."))?;
                if obsolete {
                    Some(MessageDefinition {
                        id,
                        extended: draft.extended,
                        name,
                        signals: Vec::new(),
                        error: "Definition changed".into(),
                    })
                } else {
                    Some(
                        tx.definitions
                            .iter()
                            .find(|d| {
                                d.name == name
                                    && d.id == id
                                    && d.extended == draft.extended
                                    && d.signals.len() == draft.fields.len()
                            })
                            .ok_or_else(|| {
                                format!(
                                    "No matching TX definition for {name}. Check the linked DBC."
                                )
                            })?
                            .clone(),
                    )
                }
            } else {
                if !draft.fields.is_empty() {
                    return Err("Raw templates cannot contain DBC fields.".into());
                }
                None
            };
            tx.next += 1;
            tx.rows.push(Row {
                key: tx.next,
                id: draft.id,
                ext: draft.extended,
                period: draft.period,
                data: draft.data,
                definition,
                fields: draft.fields,
                obsolete,
                scheduled: None,
            });
        }
        Ok(tx)
    }
}

#[derive(Default)]
pub struct Transmit {
    fd: crate::fd::Draft,
    rows: Vec<Row>,
    next: u64,
    definitions: Arc<[MessageDefinition]>,
    dbc_generation: u64,
    chooser: Arc<Mutex<Chooser>>,
    calculator: Arc<Mutex<Calculator>>,
}

#[derive(Default)]
struct Chooser {
    open: bool,
    selected: Option<usize>,
}

#[derive(Default)]
struct Calculator {
    open: bool,
    focus_value: bool,
    value: String,
    big: bool,
}

impl Calculator {
    fn ui(&mut self, ui: &mut Ui) {
        let id = ui.make_persistent_id("float32-input");
        // Wayland can activate the window after the first draw. Focus before
        // TextEdit consumes that frame's keyboard or clipboard events.
        if self.focus_value && ui.input(|i| i.focused) {
            ui.memory_mut(|memory| memory.request_focus(id));
            self.focus_value = false;
        }
        ui.add(
            TextEdit::singleline(&mut self.value)
                .id(id)
                .hint_text("Float32 value, e.g. 0.001")
                .desired_width(f32::INFINITY),
        );
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut self.big, false, "Little-endian");
            ui.radio_value(&mut self.big, true, "Big-endian");
        });
        if let Some(output) = float_bytes(&self.value, self.big) {
            ui.monospace(&output);
            if ui.button("Copy hex bytes").clicked() {
                ui.ctx().copy_text(output);
            }
        } else {
            ui.weak("Enter a finite float32 value.");
        }
    }
}

impl Transmit {
    fn add(&mut self, definition: Option<MessageDefinition>) {
        self.next += 1;
        self.rows.push(Row::new(self.next, definition));
    }
    pub fn tick(&mut self, engine: &mut Engine) {
        if self.dbc_generation != engine.dbc_generation {
            self.dbc_generation = engine.dbc_generation;
            self.definitions = engine
                .parser
                .dbc()
                .map(dbc_transmit::definitions)
                .unwrap_or_default()
                .into();
            // Detach any pending choice along with its old DBC snapshot.
            self.chooser = Arc::default();
            for row in &mut self.rows {
                if row.definition.is_some() {
                    row.stop(engine);
                    row.obsolete = true;
                }
                row.scheduled = None;
            }
        }
        // Only a deliberate Send can arm a row. Names can be reused, and a
        // disconnect/reconnect may happen entirely between two UI frames.
        let session = engine.tx_enabled().then_some(engine.generation);
        for row in &mut self.rows {
            if row.scheduled != session {
                row.scheduled = None;
            }
        }
    }
    pub fn active_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.scheduled.is_some())
            .count()
    }
    pub fn stop_all(&mut self, engine: &mut Engine) {
        engine.stop_all_tx();
        for row in &mut self.rows {
            row.scheduled = None;
        }
    }
    pub fn controls(&mut self, ui: &mut Ui, engine: &mut Engine) {
        let stopping = engine.tx_stopping();
        let active = self.active_count();
        let button = Button::new(
            egui::RichText::new("Stop All TX")
                .strong()
                .color(ui.visuals().error_fg_color),
        );
        if ui.add_enabled(engine.connected().is_some() && !stopping, button)
            .on_hover_text("Stop CyderVis sends and clear queued work. This application TX lock does not enable controller listen-only mode.")
            .on_disabled_hover_text("Application TX only. The controller may still acknowledge frames.")
            .clicked() {
            self.stop_all(engine);
        }
        ui.add_space(5.);
        if stopping {
            ui.label("Stopping TX…");
        } else if engine.is_browser() && !engine.tx_enabled() {
            ui.weak("Web · RX only")
                .on_hover_text("Enable sending in Transmit.");
        } else {
            ui.label(format!("{active} cyclic"));
        }
    }
    pub fn windows(&mut self, ctx: &Context) {
        if self.chooser.lock().open {
            let chooser = self.chooser.clone();
            let definitions = self.definitions.clone();
            CHOOSER.show(ctx, "Add DBC message", move |ui, close| {
                let mut chooser = chooser.lock();
                if close {
                    chooser.open = false;
                }
                if chooser.open {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for (index, m) in definitions.iter().enumerate() {
                            if ui
                                .add_enabled(
                                    m.error.is_empty(),
                                    Button::new(format!("{:08X}    {}", m.id, m.name)),
                                )
                                .on_disabled_hover_text(&m.error)
                                .clicked()
                            {
                                chooser.selected = Some(index);
                                chooser.open = false;
                            }
                        }
                    });
                }
                chooser.open
            });
        }
        let selected = self.chooser.lock().selected.take();
        if let Some(index) = selected {
            self.add(Some(self.definitions[index].clone()));
        }
        if self.calculator.lock().open {
            let calculator = self.calculator.clone();
            CALCULATOR.show(ctx, "Float32 to CAN bytes", move |ui, close| {
                let mut calculator = calculator.lock();
                if close {
                    calculator.open = false;
                }
                if calculator.open {
                    calculator.ui(ui);
                }
                calculator.open
            });
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, engine: &mut Engine) {
        if engine.is_browser() {
            ui.horizontal_wrapped(|ui| {
                if engine.tx_enabled() {
                    ui.colored_label(ui.visuals().warn_fg_color, format!("TX enabled on {}", engine.interface()));
                } else if engine.connected().is_none() {
                    ui.weak("Connect an interface to enable TX.");
                } else if engine.slot.is_some() {
                    ui.weak("Select the bus for TX above.");
                } else if ui.add_enabled(!engine.tx_stopping(), Button::new(format!("Enable TX on {}", engine.interface()))).clicked()
                    && let Err(error) = engine.enable_web_tx()
                {
                    engine.error(error);
                }
                ui.weak(if cfg!(target_arch="wasm32") {
                    "Hidden tabs can slow cyclic TX. Stop All TX, close or reload to disarm."
                } else {
                    "Cyclic sends continue in hidden tabs. Stop All TX, close or reload the page to disarm."
                });
            });
            ui.separator();
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.fd.ui(ui, engine);
        ui.horizontal_wrapped(|ui| {
            if ui.button("+ Add new").clicked() {
                self.add(None);
            }
            if ui
                .add_enabled(!self.definitions.is_empty(), Button::new("Add DBC message"))
                .on_disabled_hover_text("Load a DBC first.")
                .clicked()
            {
                let mut chooser = self.chooser.lock();
                if chooser.open {
                    CHOOSER.focus(ui.ctx());
                }
                chooser.open = true;
            }
            if ui.button("Float32 calculator").clicked() {
                let mut calculator = self.calculator.lock();
                if calculator.open {
                    CALCULATOR.focus(ui.ctx());
                }
                calculator.open = true;
                calculator.focus_value = true;
            }
            ui.weak("Set the cycle to 0 ms to send once.");
        });
        ui.separator();
        let mut remove = None;
        let mut jump = None;
        egui::ScrollArea::both()
            .id_salt("transmit rows")
            .show(ui, |ui| {
                egui::Grid::new("tx grid")
                    .striped(true)
                    .min_col_width(30.)
                    .spacing([16., 6.])
                    .show(ui, |ui| {
                        for name in [
                            "",
                            "Send",
                            "Cycle (ms)",
                            "EXT",
                            "CAN ID (hex)",
                            "Data (hex) / Signals",
                        ] {
                            ui.strong(name);
                        }
                        ui.end_row();
                        for (index, row) in self.rows.iter_mut().enumerate() {
                            if ui.button("Delete").clicked() {
                                row.stop(engine);
                                remove = Some(index);
                            }
                            let mut checked = row.scheduled.is_some();
                            let send = ui
                                .add_enabled(
                                    !row.obsolete && engine.tx_enabled() && !engine.tx_stopping(),
                                    egui::Checkbox::without_text(&mut checked),
                                )
                                .on_disabled_hover_text(if row.obsolete {
                                    "DBC changed. Add a new row."
                                } else if engine.tx_stopping() {
                                    "Waiting for the scheduler to stop."
                                } else if engine.is_browser() && engine.connected().is_some() {
                                    "Enable TX on the selected bus first."
                                } else {
                                    "Connect before sending."
                                })
                                .on_hover_text(if checked {
                                    "Stop this row"
                                } else {
                                    "Send this frame"
                                });
                            if send_toggled(&send) {
                                if checked {
                                    if let Err(e) = row.start(engine) {
                                        engine.error(e);
                                    }
                                } else {
                                    row.stop(engine);
                                }
                            }
                            let enabled = row.scheduled.is_none() && !row.obsolete;
                            let raw = row.definition.is_none();
                            let mut field =
                                |ui: &mut Ui,
                                 col: usize,
                                 value: &mut String,
                                 width: f32,
                                 editable: bool| {
                                    let id = field_id(row.key, col);
                                    let r = ui.add_enabled(
                                        editable,
                                        TextEdit::singleline(value)
                                            .id(id)
                                            .desired_width(width)
                                            .font(egui::TextStyle::Monospace),
                                    );
                                    if r.gained_focus()
                                        && let Some(mut state) = TextEdit::load_state(ui.ctx(), id)
                                    {
                                        use egui::text::{CCursor, CCursorRange};
                                        state.cursor.set_char_range(Some(CCursorRange::two(
                                            CCursor::new(0),
                                            CCursor::new(value.chars().count()),
                                        )));
                                        state.store(ui.ctx(), id);
                                    }
                                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                        jump = Some((index, col, ui.input(|i| i.modifiers.shift)));
                                    }
                                    r
                                };
                            field(ui, 0, &mut row.period, 72., enabled);
                            ui.add_enabled(
                                enabled && raw,
                                egui::Checkbox::without_text(&mut row.ext),
                            );
                            field(ui, 1, &mut row.id, 100., enabled && raw);
                            if row.obsolete {
                                ui.weak("DBC changed. Delete this row and add it again.");
                            } else if let Some(m) = &row.definition {
                                ui.vertical(|ui| {
                                    ui.strong(&m.name);
                                    for (i, (s, value)) in
                                        m.signals.iter().zip(&mut row.fields).enumerate()
                                    {
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [185., 20.],
                                                egui::Label::new(format!(
                                                    "{} [{}] {}",
                                                    s.name, s.kind, s.unit
                                                ))
                                                .truncate(),
                                            );
                                            field(ui, 2 + i, value, 124., enabled).on_hover_text(
                                                format!("Bounds {} to {}", s.min, s.max),
                                            );
                                        });
                                    }
                                });
                            } else if field(ui, 2, &mut row.data, 270., enabled).lost_focus()
                                && let Ok(data) = bytes(&row.data)
                            {
                                row.data = hex(&data);
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some((index, col, up)) = jump {
            let len = self.rows.len();
            for step in 1..=len {
                let target = &self.rows[(index + if up { len - step } else { step }) % len];
                if !target.obsolete
                    && target.scheduled.is_none()
                    && (col == 0
                        || target.definition.is_none() && col <= 2
                        || col >= 2 && col - 2 < target.fields.len())
                {
                    ui.memory_mut(|m| m.request_focus(field_id(target.key, col)));
                    break;
                }
            }
        }
        if let Some(index) = remove {
            self.rows.remove(index);
        }
    }
}

fn send_toggled(response: &egui::Response) -> bool {
    // egui treats repeat key presses as clicks on a focused checkbox. Require
    // a fresh press so a held key cannot queue sends or rearm a cyclic row.
    response.changed()
        && (response.clicked_by(egui::PointerButton::Primary)
            || response.ctx.input(|input| {
                #[cfg(not(target_arch = "wasm32"))]
                if input.has_accesskit_action_request(response.id, egui::accesskit::Action::Click) {
                    return true;
                }
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key {
                            key: Key::Space | Key::Enter,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
            }))
}

fn field_id(row: u64, col: usize) -> Id {
    Id::new(("tx", row, col))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_checkbox_ignores_held_activation_keys() {
        let ctx = Context::default();
        let frame = |events, focus| {
            let mut send = false;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let response = ui.checkbox(&mut false, "Send");
                        if focus {
                            response.request_focus();
                        }
                        send = send_toggled(&response);
                    });
                },
            );
            send
        };
        frame(vec![], true);
        for key in [Key::Space, Key::Enter] {
            let event = |pressed| {
                vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]
            };
            assert!(frame(event(true), false));
            assert!(!frame(event(true), false));
            assert!(!frame(event(false), false));
            assert!(frame(event(true), false));
            frame(event(false), false);
        }
    }

    #[test]
    fn project_round_trip_cannot_restore_scheduled_state() {
        let mut engine = Engine::new().unwrap();
        engine.load_dbc(Some("tests/transmit.dbc".into())).unwrap();
        let mut tx = Transmit::default();
        tx.tick(&mut engine);
        tx.add(Some(tx.definitions[0].clone()));
        tx.rows[0].scheduled = Some(9);
        tx.rows[0].fields = vec!["0.001".into(), "11".into(), "1".into()];
        tx.rows[0].period = "100".into();
        tx.add(None);
        tx.rows[1].data = "01 FF".into();
        let data = serde_json::to_string(&tx.templates()).unwrap();
        assert!(!data.contains("scheduled"));
        let restored =
            Transmit::restore(&mut engine, serde_json::from_str(&data).unwrap(), false).unwrap();
        assert_eq!(restored.templates(), tx.templates());
        assert_eq!(restored.active_count(), 0);
        let stale = Transmit::restore(&mut engine, tx.templates(), true).unwrap();
        assert!(stale.rows[0].encode(&engine.parser).is_err());
        assert!(stale.rows[1].encode(&engine.parser).is_ok());
    }
    #[test]
    fn raw_ids_payloads_and_cycles() {
        let parser = CanParser::new();
        let mut row = Row::new(7, None);
        row.id = "7ff".into();
        row.data = "a bc".into();
        let (frame, period) = row.encode(&parser).unwrap();
        assert_eq!(frame.data(), &[10, 188]);
        assert_eq!(period, 0);
        row.id = "800".into();
        assert!(row.encode(&parser).is_err());
        row.ext = true;
        row.period = "1".into();
        assert_eq!(row.encode(&parser).unwrap().1, 1);
        row.id = "20000000".into();
        assert!(row.encode(&parser).is_err());
        assert!(bytes("zz").is_err());
        assert!(bytes("001122334455667788").is_err());
    }
    #[test]
    fn dbc_rows_require_readding_on_database_change() {
        let mut engine = Engine::new().unwrap();
        let mut tx = Transmit::default();
        engine.load_dbc(Some("tests/transmit.dbc".into())).unwrap();
        tx.tick(&mut engine);
        tx.add(Some(tx.definitions[0].clone()));
        let row = &mut tx.rows[0];
        row.fields = vec!["0.001".into(), "11".into(), "1".into()];
        assert_eq!(
            row.encode(&engine.parser).unwrap().0.data(),
            [0x6f, 0x12, 0x83, 0x3a, 11, 1, 0, 0]
        );
        engine.load_dbc(None).unwrap();
        tx.tick(&mut engine);
        assert!(tx.rows[0].obsolete);
    }
    #[test]
    fn calculator() {
        for (value, big, expected) in [
            ("0.001", false, "6f 12 83 3a"),
            ("0.001", true, "3a 83 12 6f"),
            ("-1", false, "00 00 80 bf"),
            ("-0", false, "00 00 00 80"),
            ("1e0", true, "3f 80 00 00"),
            ("3.4028235e38", false, "ff ff 7f 7f"),
            ("1.0000000596046447753906250001", false, "01 00 80 3f"),
        ] {
            assert_eq!(float_bytes(value, big).unwrap(), expected);
        }
        for input in ["", "abc", "nan", "inf", "3.5e38", "1.2.3"] {
            assert!(float_bytes(input, false).is_none());
        }
    }
}
