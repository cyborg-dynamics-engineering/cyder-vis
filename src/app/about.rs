//! Offline project, font and library notices, following JacaPlan's About view.
use crate::{popup::Popup, updates::VERSION};
use egui::{Align2, Button, Context, CursorIcon, FontId, RichText, Ui, mutex::Mutex};
use serde::Deserialize;
use std::sync::{Arc, OnceLock};

const WINDOW: Popup = Popup::new("about-cydervis", [650., 555.], [435., 360.]);
pub(super) const MANUAL: &str = "https://cyborg-dynamics-engineering.github.io/cyder-vis/";
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const ISSUE_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");
const FONTS: &[(&str, &str)] = &[
    (
        "Ubuntu Light",
        concat!(
            "Copyright 2011 Canonical Ltd.\n\n",
            include_str!("../../licenses/third-party/egui-default-fonts/UFL.txt")
        ),
    ),
    (
        "Noto Emoji",
        concat!(
            "Copyright 2013 Google Inc. All Rights Reserved.\n\n",
            include_str!("../../licenses/third-party/egui-default-fonts/OFL.txt")
        ),
    ),
    (
        "Hack Regular",
        include_str!("../../licenses/third-party/egui-default-fonts/Hack-Regular.txt"),
    ),
    (
        "Emoji icon font",
        include_str!(
            "../../licenses/third-party/egui-default-fonts/emoji-icon-font-mit-license.txt"
        ),
    ),
];

pub(super) fn report_button(ui: &mut Ui) {
    if ui
        .button("Report an issue")
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(ISSUE_URL)
        .clicked()
    {
        ui.ctx().open_url(egui::OpenUrl::new_tab(ISSUE_URL));
    }
}

#[derive(Default)]
pub(super) struct About(Arc<Mutex<Option<Browser>>>);

impl About {
    pub(super) fn button(&self, ui: &mut Ui) {
        let response = ui.add_sized([25., 25.], Button::new("").frame(false));
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "About CyderVis")
        });
        let color = if response.hovered() || response.has_focus() {
            super::ACCENT
        } else {
            ui.visuals().text_color()
        };
        let center = response.rect.center();
        ui.painter().circle_filled(center, 8.5, color);
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            "?",
            FontId::proportional(14.),
            super::BAR,
        );
        if response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("About CyderVis")
            .clicked()
        {
            let mut state = self.0.lock();
            if state.is_some() {
                WINDOW.focus(ui.ctx());
            } else {
                *state = Some(Browser::default());
            }
        }
    }

    pub(super) fn show(&self, ctx: &Context) {
        if self.0.lock().is_none() {
            return;
        }
        let state = self.0.clone();
        WINDOW.show(ctx, "About CyderVis", move |ui, close| {
            let mut state = state.lock();
            if close || state.as_mut().is_none_or(|browser| browser.content(ui)) {
                state.take();
            }
            state.is_some()
        });
    }
}

#[derive(Deserialize)]
struct Package {
    name: String,
    license: String,
    files: Vec<(String, usize)>,
}

#[derive(Deserialize)]
struct Inventory {
    packages: Vec<Package>,
    texts: Vec<String>,
}

// Keep the dependency catalogue out of the normal application startup path.
fn inventory() -> &'static Inventory {
    static LIBRARIES: OnceLock<Inventory> = OnceLock::new();
    LIBRARIES.get_or_init(|| {
        serde_json::from_str(include_str!("../../licenses/desktop.json"))
            .expect("valid embedded desktop licence inventory")
    })
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
enum Section {
    #[default]
    Credits,
    Fonts,
    Libraries,
    Mit,
    Apache,
}

#[derive(Default)]
struct Browser {
    section: Section,
    filter: String,
    copied: bool,
}

fn diagnostics() -> String {
    let mut info = format!(
        "CyderVis {VERSION} · {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    if let Some(sha) = option_env!("GITHUB_SHA")
        && sha.len() >= 8
        && sha.bytes().all(|v| v.is_ascii_hexdigit())
    {
        info.push_str(&format!(" · commit {}", &sha[..8]));
    }
    info
}

fn text(ui: &mut Ui, notice: &str) {
    ui.add(egui::Label::new(notice.trim()).wrap().selectable(true));
}

impl Browser {
    fn content(&mut self, ui: &mut Ui) -> bool {
        let info = diagnostics();
        ui.heading("About CyderVis");
        ui.label(&info);
        ui.weak("A CAN bus visualizer, recorder and DBC editor. Licensed under MIT or Apache-2.0.");
        ui.horizontal_wrapped(|ui| {
            ui.hyperlink_to("User manual", MANUAL);
            ui.hyperlink_to("View on GitHub", REPOSITORY);
            report_button(ui);
            if ui.button("Copy diagnostic information").clicked() {
                ui.ctx().copy_text(info);
                self.copied = true;
            }
            if self.copied {
                ui.weak("Copied");
            }
        });
        ui.separator();
        super::tab_bar(ui, |ui| {
            for (section, label) in [
                (Section::Credits, "Attribution"),
                (Section::Fonts, "Fonts"),
                (Section::Libraries, "Libraries"),
                (Section::Mit, "MIT"),
                (Section::Apache, "Apache 2.0"),
            ] {
                if super::tab_button(ui, label, self.section == section, 0.) {
                    self.section = section;
                }
            }
        });
        if self.section == Section::Libraries {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Find a library…")
                    .desired_width(f32::INFINITY),
            );
        }
        egui::ScrollArea::vertical()
            .id_salt(self.section)
            .auto_shrink([false, false])
            .max_height((ui.available_height() - 44.).max(68.))
            .show(ui, |ui| match self.section {
                Section::Credits => {
                    ui.hyperlink_to(
                        "Attribution and sources on GitHub",
                        concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/ATTRIBUTION.md"),
                    );
                    text(ui, include_str!("../../NOTICE"));
                    #[cfg(any(windows, target_os = "macos"))]
                    ui.collapsing("Bundled canserver and libusb", |ui| {
                        text(ui, include_str!("../../licenses/canserver.txt"));
                    });
                    ui.collapsing("ATTRIBUTION.md", |ui| {
                        text(ui, include_str!("../../ATTRIBUTION.md"))
                    });
                }
                Section::Fonts => {
                    ui.weak("Default typefaces embedded by egui");
                    for &(name, notice) in FONTS {
                        ui.collapsing(name, |ui| text(ui, notice));
                    }
                }
                Section::Libraries => self.libraries(ui),
                Section::Mit => text(ui, include_str!("../../LICENSE-MIT")),
                Section::Apache => text(ui, include_str!("../../LICENSE-APACHE")),
            });
        ui.separator();
        ui.button("Close").clicked()
    }

    fn libraries(&self, ui: &mut Ui) {
        let data = inventory();
        let filter = self.filter.trim().to_ascii_lowercase();
        let mut found = false;
        for package in &data.packages {
            if !filter.is_empty() && !package.name.to_ascii_lowercase().contains(&filter) {
                continue;
            }
            found = true;
            ui.collapsing(&package.name, |ui| {
                ui.label(RichText::new(&package.license).strong());
                for (file, id) in &package.files {
                    ui.collapsing(file, |ui| text(ui, &data.texts[*id]));
                }
            });
        }
        if !found {
            ui.weak("No matching library.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_resolve_offline_for_every_library_and_font() {
        let data = inventory();
        for package in &data.packages {
            assert!(
                !package.license.is_empty() && !package.files.is_empty(),
                "{}",
                package.name
            );
            for (file, index) in &package.files {
                assert!(!file.is_empty() && !data.texts[*index].trim().is_empty());
            }
        }
        for name in ["egui ", "ring ", "crosscan ", "reqwest ", "webpki-roots "] {
            assert!(
                data.packages.iter().any(|p| p.name.starts_with(name)),
                "{name}"
            );
        }
        assert!(FONTS.iter().all(|(_, notice)| notice.contains("Copyright")));
    }
}
