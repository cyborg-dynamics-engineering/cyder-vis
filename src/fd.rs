//! A live FD connection uses only the rates read back from SocketCAN.
//! RX can still be useful on a virtual bus with no timing information.
use crate::frame::CanFrame;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Rates {
    pub nominal: u32,
    pub data: u32,
}
impl Rates {
    pub fn known(self) -> bool {
        self.nominal > 0 && self.data >= self.nominal
    }
    pub fn validate(self, current: Option<Self>, frame: &CanFrame) -> Result<(), String> {
        if !self.known() || current != Some(self) || frame.rates != Some(self) {
            return Err("Check the connected adapter and both FD bitrates before arming.".into());
        }
        if !matches!(frame.fd_flags, Some(0 | 1))
            || frame.is_rtr()
            || frame.is_error()
            || frame.id()
                > if frame.is_extended() {
                    0x1fff_ffff
                } else {
                    0x7ff
                }
            || !CanFrame::LENGTHS.contains(&frame.data().len())
        {
            return Err("Invalid CAN FD frame. ESI is receive-only.".into());
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Draft {
    id: String,
    payload: String,
    extended: bool,
    brs: bool,
    arm: Option<(u64, u64)>,
}
#[test]
fn fd_input_rejects_padding_reserved_flags_and_wrong_bitrates() {
    let rates = Rates {
        nominal: 500000,
        data: 2000000,
    };
    let mut draft = Draft {
        id: "800".into(),
        brs: true,
        ..Default::default()
    };
    assert!(draft.frame(rates).is_err());
    draft.extended = true;
    for invalid in ["0".into(), "gg".into(), "aa".repeat(9), "00".repeat(65)] {
        draft.payload = invalid;
        assert!(draft.frame(rates).is_err());
    }
    draft.payload = "CD".repeat(64);
    let fast = draft.frame(rates).unwrap();
    draft.brs = false;
    let slow = draft.frame(rates).unwrap();
    assert_eq!((slow.dlc(), slow.data().len()), (15, 64));
    assert!(fast.nominal_bits() < slow.nominal_bits() && slow.nominal_bits() > 512);
    assert!(
        draft
            .frame(Rates {
                data: 250000,
                ..rates
            })
            .is_err()
    );
    assert!(draft.frame(Rates::default()).is_err());
    draft.id = "20000000".into();
    assert!(draft.frame(rates).is_err());
}
impl Draft {
    fn frame(&self, rates: Rates) -> Result<CanFrame, String> {
        let text = self.id.trim();
        let id = u32::from_str_radix(text.strip_prefix("0x").unwrap_or(text), 16)
            .map_err(|_| "Enter a hexadecimal CAN ID.")?;
        let data: String = self.payload.split_whitespace().collect();
        if data.len() > 128
            || !data.len().is_multiple_of(2)
            || !data.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Enter complete hex byte pairs up to 64 bytes.".into());
        }
        let bytes = data
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect::<Vec<_>>();
        let mut frame = CanFrame::fd(id, self.extended, u8::from(self.brs), &bytes)?;
        frame.rates = Some(rates);
        rates.validate(Some(rates), &frame)?;
        Ok(frame)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ui(&mut self, ui: &mut egui::Ui, engine: &mut crate::engine::Engine) {
        let Some(rates) = engine.fd else {
            self.arm = None;
            return;
        };
        if !rates.known() {
            ui.weak("FD receive only · the adapter did not report both bitrates.");
            self.arm = None;
            return;
        }
        let generation = (engine.generation, engine.tx_epoch);
        if !engine.tx_enabled() || self.arm != Some(generation) {
            self.arm = None;
        }
        ui.collapsing(
            format!(
                "CAN FD · {} · {} / {} bit/s · one shot",
                engine.interface(),
                rates.nominal,
                rates.data
            ),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut changed = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.id)
                                .hint_text("Hex ID")
                                .desired_width(95.),
                        )
                        .changed();
                    changed |= ui.checkbox(&mut self.extended, "Extended").changed();
                    changed |= ui.checkbox(&mut self.brs, "BRS").changed();
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.payload)
                                .hint_text("Hex bytes")
                                .desired_width(280.),
                        )
                        .changed();
                    if changed {
                        self.arm = None;
                    }
                    match self.frame(rates) {
                        Err(e) => {
                            ui.weak(e);
                        }
                        Ok(frame) => {
                            ui.label(format!("DLC {} · {} B", frame.dlc(), frame.data().len()));
                            let mut armed = self.arm.is_some();
                            if ui
                                .add_enabled(
                                    engine.tx_enabled(),
                                    egui::Checkbox::new(&mut armed, "Arm once"),
                                )
                                .changed()
                            {
                                self.arm = armed.then_some(generation);
                            }
                            if ui
                                .add_enabled(armed, egui::Button::new("Send FD"))
                                .clicked()
                                && let Some(token) = self.arm.take()
                                && let Err(e) = engine.send_fd(token, frame)
                            {
                                engine.error(e);
                            }
                        }
                    }
                });
            },
        );
    }
}
