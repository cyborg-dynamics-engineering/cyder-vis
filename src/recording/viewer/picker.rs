use crate::popup::Popup;
use egui::mutex::Mutex;
use std::{collections::HashSet, sync::Arc};

const OFFLINE: Popup = Popup::new("mf4-message-filter", [540., 510.], [380., 300.]);
const LIVE: Popup = Popup::new("live-message-filter", [540., 510.], [380., 300.]);

/// Each deferred viewport edits its own draft. Only Apply publishes it to
/// the owner, so live and offline filters may be open at the same time.
pub struct MessagePicker {
    draft: Arc<Mutex<Draft>>,
    pub selected: HashSet<String>,
    pub non_decoded: bool,
}

struct Entry {
    name: String,
    count: Option<u64>,
    checked: bool,
}

struct Draft {
    entries: Vec<Entry>,
    raw_count: Option<u64>,
    non_decoded: bool,
    result: Option<bool>,
}

impl MessagePicker {
    pub fn new(
        names: impl IntoIterator<Item = String>,
        selected: Option<&HashSet<String>>,
        non_decoded: bool,
    ) -> Self {
        let mut names: Vec<_> = names.into_iter().collect();
        names.sort_unstable();
        names.dedup();
        Self::from_entries(
            names.into_iter().map(|name| (name, None)),
            None,
            selected,
            non_decoded,
        )
    }

    pub(super) fn for_capture(index: &super::worker::Index) -> Self {
        Self::from_entries(
            index
                .messages
                .iter()
                .map(|(name, count)| (name.clone(), Some(*count))),
            Some(index.non_decoded),
            index.filter.messages.as_ref(),
            index.filter.non_decoded,
        )
    }

    fn from_entries(
        names: impl Iterator<Item = (String, Option<u64>)>,
        raw_count: Option<u64>,
        selection: Option<&HashSet<String>>,
        non_decoded: bool,
    ) -> Self {
        let mut selected = HashSet::new();
        let entries = names
            .map(|(name, count)| {
                let checked = selection.is_none_or(|set| set.contains(&name));
                if checked {
                    selected.insert(name.clone());
                }
                Entry {
                    name,
                    count,
                    checked,
                }
            })
            .collect();
        Self {
            draft: Arc::new(Mutex::new(Draft {
                entries,
                raw_count,
                non_decoded,
                result: None,
            })),
            selected,
            non_decoded,
        }
    }

    fn popup(&self) -> Popup {
        if self.draft.lock().raw_count.is_some() {
            OFFLINE
        } else {
            LIVE
        }
    }

    pub fn focus(&self, ctx: &egui::Context) {
        self.popup().focus(ctx);
    }

    fn result(&mut self) -> Option<bool> {
        let mut draft = self.draft.lock();
        let apply = draft.result?;
        if apply {
            self.selected = draft
                .entries
                .drain(..)
                .filter_map(|entry| entry.checked.then_some(entry.name))
                .collect();
            self.non_decoded = draft.non_decoded;
        }
        Some(apply)
    }

    /// Returns Some(true) for Apply, Some(false) for Cancel and None while editing.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        if let Some(result) = self.result() {
            return Some(result);
        }
        let state = Arc::downgrade(&self.draft);
        let title = if self.draft.lock().raw_count.is_some() {
            "Filter MF4 messages"
        } else {
            "Filter live messages"
        };
        self.popup().show(ctx, title, move |ui, close| {
            let Some(state) = state.upgrade() else {
                return false;
            };
            let mut draft = state.lock();
            if draft.result.is_none() {
                draft.result = if close { Some(false) } else { draft.draw(ui) };
            }
            draft.result.is_none()
        });
        // An embedded viewport can also complete during this very frame.
        self.result()
    }
}

impl Draft {
    fn select_all(&mut self, enabled: bool) {
        for entry in &mut self.entries {
            entry.checked = enabled;
        }
        self.non_decoded = enabled;
    }

    fn draw(&mut self, ui: &mut egui::Ui) -> Option<bool> {
        ui.label(if self.raw_count.is_some() {
            "Choose messages from this capture. Stored signal groups are always included."
        } else {
            "Choose message types from the loaded DBC."
        });
        ui.horizontal(|ui| {
            if ui.button("Select all").clicked() {
                self.select_all(true);
            }
            if ui.button("Deselect all").clicked() {
                self.select_all(false);
            }
        });
        ui.separator();
        let height = ui
            .spacing()
            .interact_size
            .y
            .max(ui.text_style_height(&egui::TextStyle::Body));
        let footer = height * 2.0 + ui.spacing().item_spacing.y * 4.0 + 16.;
        egui::ScrollArea::vertical()
            .max_height((ui.available_height() - footer).max(height))
            .auto_shrink([false, false])
            .show_rows(ui, height, self.entries.len(), |ui, range| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                for entry in &mut self.entries[range] {
                    let label = match entry.count {
                        Some(count) => format!("{} ({count} frames)", entry.name),
                        None => entry.name.clone(),
                    };
                    ui.checkbox(&mut entry.checked, label.as_str())
                        .on_hover_text(label);
                }
            });
        let raw_label = match self.raw_count {
            Some(count) => format!("Non-Decoded Frames ({count})"),
            None => "Non-Decoded Frames".to_owned(),
        };
        ui.checkbox(&mut self.non_decoded, raw_label);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Apply").clicked() {
                Some(true)
            } else if ui.button("Cancel").clicked() {
                Some(false)
            } else {
                None
            }
        })
        .inner
    }
}
