//! Separate tool windows must process their own input even if the compositor
//! stops repainting the parent. See JacaPlan's Shared projects window.
use egui::{
    Context, Key, Modifiers, Ui, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId,
    mutex::Mutex,
};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

#[cfg(any(target_os = "linux", test))]
pub mod clipboard;
#[cfg(test)]
pub mod testing;

pub(crate) const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

#[cfg(target_arch = "wasm32")]
pub fn viewport(size: [f32; 2], minimum: [f32; 2]) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_inner_size(size)
        .with_min_inner_size(minimum)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn viewport(size: [f32; 2], minimum: [f32; 2]) -> ViewportBuilder {
    static ICON: OnceLock<Arc<egui::IconData>> = OnceLock::new();
    let icon = ICON.get_or_init(|| {
        Arc::new(eframe::icon_data::from_png_bytes(ICON_PNG).expect("embedded window icon"))
    });
    let builder = ViewportBuilder::default();
    // Wayland matches every top-level window to the same desktop entry.
    #[cfg(target_os = "linux")]
    let builder = builder.with_app_id(if crate::local_data::deb_installed() {
        "com.cyborgdynamics.CyderVis"
    } else {
        env!("CARGO_PKG_NAME")
    });
    builder
        .with_inner_size(size)
        .with_min_inner_size(minimum)
        .with_icon(icon.clone())
}

#[derive(Clone, Copy)]
pub struct Popup {
    key: &'static str,
    size: [f32; 2],
    minimum: [f32; 2],
}

impl Popup {
    pub const fn new(key: &'static str, size: [f32; 2], minimum: [f32; 2]) -> Self {
        Self { key, size, minimum }
    }

    pub fn id(self) -> ViewportId {
        ViewportId::from_hash_of(self.key)
    }

    pub fn focus(self, ctx: &Context) {
        if !ctx.embed_viewports() {
            ctx.send_viewport_cmd_to(self.id(), ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(self.id(), ViewportCommand::Focus);
            ctx.request_repaint_of(self.id());
        }
    }

    /// The callback gets a close request (X or Escape) and returns whether the
    /// window should stay open. Closing a child wakes only its direct owner.
    pub fn show(
        self,
        ctx: &Context,
        title: impl Into<String>,
        draw: impl Fn(&mut Ui, bool) -> bool + Send + Sync + 'static,
    ) {
        let title = title.into();
        let builder = viewport(self.size, self.minimum)
            .with_title(&title)
            .with_decorations(true)
            .with_active(true);
        let parent = ctx.viewport_id();
        ctx.show_viewport_deferred(self.id(), builder, move |ctx, class| {
            let escape = !egui::Popup::is_any_open(ctx)
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            if class == ViewportClass::Embedded {
                // Headless egui and integrations without native child windows.
                egui::Window::new(&title)
                    .id(self.id().0)
                    .collapsible(false)
                    .default_size(self.size)
                    .min_size(self.minimum)
                    .show(ctx, |ui| {
                        if !draw(ui, escape) {
                            ctx.request_repaint();
                        }
                    });
                return;
            }
            let close = ctx.input(|i| i.viewport().close_requested());
            let keep = egui::CentralPanel::default()
                .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(14.))
                .show(ctx, |ui| {
                    ui.push_id(self.key, |ui| draw(ui, close || escape)).inner
                })
                .inner;
            if !keep {
                ctx.request_repaint_of(parent);
            } else if close {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        });
    }
}

/// An answer is consumed once, on the next pass of the window that asked.
#[derive(Default)]
pub struct Confirm {
    answer: Arc<Mutex<Option<bool>>>,
}

impl Confirm {
    pub fn window(key: &'static str) -> Popup {
        Popup::new(key, [480., 195.], [360., 150.])
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        key: &'static str,
        title: &'static str,
        message: impl Into<String>,
        cancel: &'static str,
        accept: &'static str,
    ) -> Option<bool> {
        let message = message.into();
        self.show_with(ctx, Self::window(key), title, move |ui| {
            ui.heading(title);
            egui::ScrollArea::vertical()
                .max_height((ui.available_height() - 44.).max(32.))
                .show(ui, |ui| {
                    ui.label(&message);
                });
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if !cancel.is_empty() && ui.button(cancel).clicked() {
                    return Some(false);
                }
                ui.button(accept).clicked().then_some(true)
            })
            .inner
        })
    }

    pub fn show_with(
        &mut self,
        ctx: &Context,
        window: Popup,
        title: &'static str,
        draw: impl Fn(&mut Ui) -> Option<bool> + Send + Sync + 'static,
    ) -> Option<bool> {
        if let Some(answer) = self.answer.lock().take() {
            return Some(answer);
        }
        let answer = self.answer.clone();
        window.show(ctx, title, move |ui, close| {
            let mut result = answer.lock();
            if result.is_none() {
                *result = if close { Some(false) } else { draw(ui) };
            }
            result.is_none()
        });
        self.answer.lock().take()
    }
}
