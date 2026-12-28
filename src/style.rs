use egui::{Color32, Context, Stroke, vec2};
pub(crate) const ACCENT: Color32 = Color32::from_rgb(74, 211, 190);
pub(crate) const BAR: Color32 = Color32::from_rgb(27, 35, 46);

pub(crate) fn theme(ctx: &Context) {
    // Hack ships with egui and supplies arrows missing from the regular UI fonts.
    let mut fonts = egui::FontDefinitions::default();
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .push("Hack".into());
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = vec2(9., 6.);
        style.spacing.button_padding = vec2(10., 5.);
        style.spacing.interact_size.y = 25.;
        let v = &mut style.visuals;
        v.panel_fill = Color32::from_rgb(19, 25, 34);
        v.window_fill = BAR;
        v.faint_bg_color = Color32::from_white_alpha(6);
        v.extreme_bg_color = Color32::from_rgb(16, 22, 30);
        v.selection.bg_fill = Color32::from_rgb(28, 84, 85);
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.hyperlink_color = ACCENT;
        v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(206, 218, 230);
        v.widgets.noninteractive.bg_stroke.color = Color32::from_rgb(53, 65, 79);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(43, 56, 71);
        v.widgets.inactive.bg_fill = Color32::from_rgb(43, 56, 71);
        v.widgets.inactive.fg_stroke.color = Color32::from_rgb(220, 229, 239);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(53, 76, 91);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        v.warn_fg_color = Color32::from_rgb(247, 192, 103);
        v.error_fg_color = Color32::from_rgb(255, 131, 132);
    });
}
