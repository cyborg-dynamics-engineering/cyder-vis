use egui::{
    Event, Key, Modifiers, MouseWheelUnit, PointerButton, RawInput, Rect, ViewportId, pos2, vec2,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Frame {
    pub fresh: bool,
    visible: bool,
    size: [u16; 2],
    scale: f32,
    focused: bool,
    modifiers: u8,
    events: Vec<Input>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Input {
    Move(f32, f32),
    Leave,
    Button(f32, f32, u8, bool, u8),
    Wheel(f32, f32, u8),
    Key(String, bool, bool, u8),
    Text(String),
    Paste(String),
    Copy,
    Cut,
    Focus(bool),
}

fn modifiers(bits: u8) -> Modifiers {
    Modifiers {
        alt: bits & 1 != 0,
        ctrl: bits & 2 != 0,
        shift: bits & 4 != 0,
        mac_cmd: bits & 8 != 0,
        command: bits & 10 != 0,
    }
}

impl Input {
    fn event(self) -> Option<Event> {
        Some(match self {
            Self::Move(x, y) => Event::PointerMoved(pos2(x, y)),
            Self::Leave => Event::PointerGone,
            Self::Button(x, y, button, pressed, bits) => Event::PointerButton {
                pos: pos2(x, y),
                button: match button {
                    0 => PointerButton::Primary,
                    1 => PointerButton::Middle,
                    2 => PointerButton::Secondary,
                    _ => return None,
                },
                pressed,
                modifiers: modifiers(bits),
            },
            Self::Wheel(x, y, bits) => Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(-x, -y),
                modifiers: modifiers(bits),
            },
            Self::Key(key, pressed, repeat, bits) => Event::Key {
                key: Key::from_name(&key)?,
                physical_key: None,
                pressed,
                repeat,
                modifiers: modifiers(bits),
            },
            Self::Text(text) => Event::Text(text),
            Self::Paste(text) => Event::Paste(text),
            Self::Copy => Event::Copy,
            Self::Cut => Event::Cut,
            Self::Focus(focused) => Event::WindowFocused(focused),
        })
    }
}

impl Frame {
    pub fn into_raw(self, time: f64) -> RawInput {
        let size = vec2(
            self.size[0].clamp(320, 8192) as f32,
            self.size[1].clamp(240, 8192) as f32,
        );
        let rect = Rect::from_min_size(egui::Pos2::ZERO, size);
        let mut input = RawInput {
            time: Some(time),
            screen_rect: Some(rect),
            focused: self.focused,
            modifiers: modifiers(self.modifiers),
            events: if self.visible && !self.fresh {
                self.events.into_iter().filter_map(Input::event).collect()
            } else {
                vec![Event::PointerGone]
            },
            ..Default::default()
        };
        let window = input.viewports.entry(ViewportId::ROOT).or_default();
        window.native_pixels_per_point = Some(self.scale.clamp(0.5, 3.));
        window.inner_rect = Some(rect);
        window.fullscreen = Some(true);
        window.focused = Some(input.focused);
        input
    }
}
