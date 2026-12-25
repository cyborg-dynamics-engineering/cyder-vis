//! Wayland may only offer a clipboard selection to windows that already
//! existed when the text was copied. Keep a listener alive from startup,
//! following JacaPlan's workaround for pasting into a new viewport.
use egui::{Event, Key};
#[cfg(target_os = "linux")]
pub type Listener = std::sync::Arc<egui::mutex::Mutex<egui_winit::clipboard::Clipboard>>;

#[cfg(target_os = "linux")]
pub fn install(cc: &eframe::CreationContext<'_>) -> Option<Listener> {
    use egui::{ViewportId, mutex::Mutex};
    use egui_winit::{
        clipboard::Clipboard,
        winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle},
    };
    use std::sync::Arc;

    let display = cc.display_handle().ok()?.as_raw();
    if !matches!(display, RawDisplayHandle::Wayland(_)) {
        return None;
    }
    let listener = Arc::new(Mutex::new(Clipboard::new(Some(display))));
    // Only the app owns the clipboard, since the egui Context can outlive
    // the native display.
    let clipboard = Arc::downgrade(&listener);
    cc.egui_ctx.on_begin_pass(
        "Wayland child window paste",
        Arc::new(move |ctx| {
            let viewport = ctx.viewport_id();
            if viewport == ViewportId::ROOT {
                return;
            }
            let key = viewport.0.with("paste-handled");
            let mut handled = ctx.data(|d| d.get_temp::<bool>(key)).unwrap_or_default();
            let retry = ctx.input(|i| missed_paste(&mut handled, &i.events) && i.focused);
            ctx.data_mut(|d| d.insert_temp(key, handled));
            if retry
                && let Some(clipboard) = clipboard.upgrade()
                && let Some(text) = clipboard.lock().get()
                && !text.is_empty()
            {
                ctx.input_mut(|i| i.events.push(Event::Paste(text.replace("\r\n", "\n"))));
            }
        }),
    );
    Some(listener)
}

// egui-winit consumes Ctrl+V on press even without a clipboard offer. A
// release without a corresponding paste or ordinary V press signals a miss.
fn missed_paste(handled: &mut bool, events: &[Event]) -> bool {
    let mut retry = false;
    for event in events {
        match event {
            Event::Paste(_)
            | Event::Key {
                key: Key::V,
                pressed: true,
                ..
            } => *handled = true,
            Event::Key {
                key: Key::V,
                pressed: false,
                modifiers,
                ..
            } => {
                retry |= modifiers.command && !*handled;
                *handled = false;
            }
            Event::WindowFocused(false) => *handled = false,
            _ => {}
        }
    }
    retry
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_only_a_missing_paste_even_when_release_is_in_the_next_frame() {
        let key = |pressed, modifiers| Event::Key {
            key: Key::V,
            physical_key: None,
            modifiers,
            repeat: false,
            pressed,
        };
        let release = || key(false, egui::Modifiers::COMMAND);
        let mut handled = false;
        assert!(missed_paste(&mut handled, &[release()]));
        assert!(!missed_paste(&mut handled, &[Event::Paste("0.125".into())]));
        assert!(!missed_paste(&mut handled, &[release()]));
        assert!(missed_paste(&mut handled, &[release()]));
        assert!(!missed_paste(
            &mut handled,
            &[Event::Paste("1".into()), release()]
        ));
        let plain_v = key(true, egui::Modifiers::NONE);
        assert!(!missed_paste(&mut handled, &[plain_v, release()]));
    }
}
