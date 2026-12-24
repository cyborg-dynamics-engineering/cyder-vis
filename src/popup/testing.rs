//! Drive a real deferred callback without repainting its owner. A covered
//! parent may get no redraws at all from the Wayland compositor.
use egui::{
    Context, Event, FullOutput, Pos2, RawInput, Rect, ViewportClass, ViewportEvent, ViewportId,
};

pub fn child_frame(
    ctx: &Context,
    parent: &FullOutput,
    id: ViewportId,
    events: Vec<Event>,
    close: bool,
) -> FullOutput {
    let child = &parent.viewport_output[&id];
    assert!(child.class == ViewportClass::Deferred);
    assert_eq!(child.builder.decorations, Some(true));
    let mut input = RawInput {
        viewport_id: id,
        screen_rect: Some(Rect::from_min_size(
            Pos2::ZERO,
            child.builder.inner_size.unwrap(),
        )),
        events,
        ..Default::default()
    };
    let info = input.viewports.entry(id).or_default();
    info.parent = Some(child.parent);
    if close {
        info.events.push(ViewportEvent::Close);
    }
    let draw = child.viewport_ui_cb.as_ref().unwrap();
    ctx.run(input, |ctx| draw(ctx))
}

pub fn button_pos(output: &FullOutput, label: &str) -> Pos2 {
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing button {label}"))
}

pub fn pointer_input(pos: Pos2, pressed: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

pub fn press(label: &str, mut draw: impl FnMut(Vec<Event>) -> FullOutput) -> FullOutput {
    draw(vec![]);
    let pos = button_pos(&draw(vec![]), label);
    draw(vec![Event::PointerMoved(pos)]);
    draw(pointer_input(pos, true));
    draw(pointer_input(pos, false))
}
