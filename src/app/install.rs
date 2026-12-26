use super::ACCENT;
use crate::{
    popup::{Confirm, Popup},
    system_tools::{APT_INSTALL_COMMAND, InstallPrompt},
};
use egui::{
    Align, Context, CornerRadius, CursorIcon, Frame, Label, Layout, RichText, Sense, Stroke, Ui,
    vec2,
};

const KEY: &str = "install-can-tools";
const OPEN_TERMINAL: &str = "Open in terminal";

pub(super) fn show(ctx: &Context, dialog: &mut Confirm, prompt: &InstallPrompt) -> Option<bool> {
    match prompt {
        InstallPrompt::LinuxApt => dialog.show_with(
            ctx,
            Popup::new(KEY, [446., 176.], [390., 176.]),
            "Install can-utils",
            apt_dialog,
        ),
        InstallPrompt::LinuxOther => dialog.show(
            ctx,
            KEY,
            "Install can-utils",
            "CyderVis could not find candump or cansend on PATH. Install can-utils using your distribution’s package manager.",
            "",
            "OK",
        ),
        InstallPrompt::Mac => dialog.show(
            ctx,
            KEY,
            "Install Cyder CAN Utils",
            "Install Cyder CAN Utils v0.2.2 to start a CAN adapter on this Mac. You can use the dashboard example and open recordings without it.",
            "Later",
            "Open Cyder CAN Utils downloads",
        ),
    }
}

fn apt_dialog(ui: &mut Ui) -> Option<bool> {
    ui.heading(RichText::new("Install can-utils").strong());
    ui.label("CyderVis needs candump and cansend to connect to a CAN bus.");
    ui.add_space(8.);
    let open = Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(6)
        .show(ui, command_row)
        .inner;
    ui.add_space(6.);
    let later = ui.horizontal(|ui| {
        ui.weak("Press Enter in the terminal to run the command.");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.button("Later").clicked()
        })
        .inner
    });
    if open {
        Some(true)
    } else {
        later.inner.then_some(false)
    }
}

fn command_row(ui: &mut Ui) -> bool {
    ui.spacing_mut().interact_size.y = 44.;
    ui.horizontal(|ui| {
        ui.add_space(14.);
        ui.add(
            Label::new(RichText::new("$").monospace().size(15.).color(ACCENT)).selectable(false),
        );
        ui.add(
            Label::new(
                RichText::new(APT_INSTALL_COMMAND)
                    .monospace()
                    .size(15.)
                    .strong(),
            )
            .selectable(true),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), terminal_button)
            .inner
    })
    .inner
}

fn terminal_button(ui: &mut Ui) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(48., 44.), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), OPEN_TERMINAL)
    });
    let fill = if response.is_pointer_button_down_on() {
        ACCENT.gamma_multiply(0.8)
    } else if response.hovered() || response.has_focus() {
        ACCENT.lerp_to_gamma(egui::Color32::WHITE, 0.22)
    } else {
        ACCENT
    };
    let corners = CornerRadius {
        nw: 0,
        sw: 0,
        ne: 5,
        se: 5,
    };
    ui.painter().rect_filled(rect, corners, fill);

    // Draw the arrow independently of the platform's available font glyphs.
    let center = rect.center();
    let tip = center + vec2(8., 0.);
    let stroke = Stroke::new(2.0_f32, ui.visuals().extreme_bg_color);
    ui.painter()
        .line_segment([center - vec2(8., 0.), tip], stroke);
    ui.painter().add(egui::Shape::line(
        vec![tip - vec2(7., 7.), tip, tip + vec2(-7., 7.)],
        stroke,
    ));
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(OPEN_TERMINAL)
        .clicked()
}
