//! Read-only MF4 capture browser. The window owns a cancellable session separate
//! from live CAN and recording. Only metadata and one page reach the GUI thread.
mod comparison;
mod picker;
mod playback;
#[cfg(test)]
mod tests;
mod worker;

use super::{
    offline::{ExportSize, FilterSpec},
    reader::{GroupInfo, Page},
};
use crate::popup::{Confirm, Popup};
use egui::{Button, Context, Label, RichText, Ui, mutex::Mutex};
pub use picker::MessagePicker;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc::TryRecvError},
    time::Duration,
};
use worker::{Command, Index, Reply, Worker};

const PAGE_SIZE: usize = 500;
const VIEWER: Popup = Popup::new("mf4-viewer", [990., 620.], [590., 360.]);

#[derive(Default)]
pub struct Viewer {
    state: Arc<Mutex<Option<Browser>>>,
}

impl Viewer {
    pub fn take_probe(&self) -> Option<crate::probe::Input> {
        self.state.lock().as_mut()?.probe.take()
    }
    pub fn use_map(
        &mut self,
        ctx: &Context,
        parser: crate::can_parser::CanParser,
        label: String,
    ) -> Result<(), String> {
        self.open(ctx);
        let mut guard = self.state.lock();
        let browser = guard.as_mut().unwrap();
        if browser.locked() {
            return Err("Finish the current viewer operation first.".into());
        }
        browser.start(Command::Map(parser, label));
        Ok(())
    }
    pub fn busy(&self) -> bool {
        self.state.lock().as_ref().is_some_and(Browser::locked)
    }

    pub fn open(&mut self, ctx: &Context) {
        let mut state = self.state.lock();
        if let Some(browser) = state.as_ref() {
            if let Some(picker) = &browser.picker {
                picker.focus(ctx);
            } else if browser.confirm.is_some() {
                Confirm::window("mf4-convert").focus(ctx);
            } else {
                VIEWER.focus(ctx);
            }
        } else {
            *state = Some(Browser::default());
        }
    }

    pub fn show(&mut self, ctx: &Context) {
        if self.state.lock().is_none() {
            return;
        }
        // The viewport may redraw independently of its parent. A stale callback
        // must never keep a capture or background export alive after closing.
        let state = Arc::downgrade(&self.state);
        VIEWER.show(ctx, "MF4 capture viewer", move |ui, close| {
            let Some(state) = state.upgrade() else {
                return false;
            };
            let mut state = state.lock();
            if close {
                state.take();
                return false;
            }
            let Some(browser) = state.as_mut() else {
                return false;
            };
            browser.draw(ui);
            true
        });
    }
}

#[derive(Default)]
struct Browser {
    comparison: comparison::Comparison,
    probe: Option<crate::probe::Input>,
    playback: Option<playback::Playback>,
    seek_row: Option<usize>,
    structured: bool,
    csv_range: bool,
    worker: Option<Worker>,
    busy: Option<&'static str>,
    status: String,
    error: bool,
    index: Index,
    page: Option<Page>,
    selected: Option<usize>,
    reset_scroll: bool,
    filter_text: String,
    picker: Option<MessagePicker>,
    estimate: Option<ExportSize>,
    confirm: Option<PendingExport>,
    confirmation: Confirm,
}

struct PendingExport {
    path: PathBuf,
    prompt: String,
}

impl PendingExport {
    fn new(path: PathBuf, size: ExportSize) -> Self {
        // Check for a replacement once when the user chooses the destination.
        // A network folder can be slow to access on each redraw.
        let prompt = format!(
            "Estimated CSV size: {} ({} bytes)\n{} rows across all channel groups, with current filters and decoding.\n\n{}{}",
            bytes(size.bytes),
            size.bytes,
            size.rows,
            path.display(),
            if path.exists() {
                "\nThis file will be replaced."
            } else {
                ""
            }
        );
        Self { path, prompt }
    }
}

impl Browser {
    fn draw(&mut self, ui: &mut Ui) {
        self.poll();
        if self.probe.is_some() {
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
        ui.add_enabled_ui(!self.locked(), |ui| {
            self.toolbar(ui);
            self.filters(ui);
            self.navigation(ui);
            if self.index.path.is_some() {
                self.comparison_ui(ui);
                if self.playback.is_some() {
                    self.playback_ui(ui);
                } else if ui.button("Open timeline").clicked() {
                    self.start(Command::Replay);
                }
            }
        });
        if let Some(label) = self.busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(label);
            });
        } else if !self.status.is_empty() {
            let mut text = RichText::new(&self.status);
            if self.error {
                text = text.color(ui.visuals().error_fg_color);
            }
            ui.add(Label::new(text).truncate())
                .on_hover_text(&self.status);
        }
        ui.separator();
        self.table(ui);
        self.filter_dialog(ui.ctx());
        self.export_dialog(ui.ctx());
        if self.busy.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(35));
        }
    }

    fn locked(&self) -> bool {
        self.busy.is_some()
            || self.picker.is_some()
            || self.estimate.is_some()
            || self.confirm.is_some()
    }

    fn start(&mut self, command: Command) {
        if self.locked() {
            return;
        }
        let worker = self.worker.get_or_insert_with(Worker::new);
        let label = command.status();
        self.error = false;
        match worker.commands.try_send(command) {
            Ok(()) => self.busy = Some(label),
            Err(err) => self.fail(format!("MF4 reader is busy or unavailable: {err}")),
        }
    }

    fn fail(&mut self, message: String) {
        self.busy = None;
        self.status = message;
        self.error = true;
    }

    fn poll(&mut self) {
        if self.busy.is_none() {
            return;
        }
        let Some(worker) = self.worker.as_ref() else {
            return;
        };
        let result = match worker.replies.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.worker = None;
                self.fail("MF4 worker stopped. Reopen the capture to continue.".into());
                return;
            }
        };
        self.busy = None;
        match result {
            Ok(Reply::Comparison(report)) => self.comparison.report = Some(report),
            Ok(Reply::Probe(input)) => self.probe = Some(input),
            Ok(Reply::Replay(replay)) => {
                let n = self.comparison.seek.take().map_or(0, |t| replay.seek(t));
                let mut play = playback::Playback::new(replay);
                play.select(n);
                self.playback = Some(play);
                self.show_event(n);
            }
            Ok(Reply::Slice(path)) => {
                self.status = format!("Saved time slice to {}", path.display())
            }
            Err(err) => self.fail(err),
            Ok(Reply::Indexed { index, new_file }) => {
                self.comparison.report = None;
                self.comparison.seek = None;
                self.playback = None;
                self.seek_row = None;
                let group = if new_file {
                    0
                } else {
                    self.page.as_ref().map_or(0, |p| p.group)
                };
                self.filter_text.clone_from(&index.filter.candump);
                self.index = *index;
                self.page = None;
                self.selected = None;
                if self.index.info.is_none() {
                    self.status = "DBC updated.".into();
                } else if self.groups().is_empty() {
                    self.status = "This capture contains no recorded samples.".into();
                } else {
                    self.request_page(group, 1);
                }
            }
            Ok(Reply::Page(page)) => {
                self.status = if page.rows.is_empty() {
                    "No samples in this group for the current selection."
                } else if self
                    .index
                    .info
                    .as_ref()
                    .is_some_and(|info| info.version == "candump")
                {
                    "Read-only capture · Times are as recorded in the candump log."
                } else {
                    "Read-only capture · Times are relative to the file’s start time."
                }
                .into();
                self.page = Some(page);
                self.selected = self.seek_row.take();
                self.reset_scroll = true;
            }
            Ok(Reply::Estimated(size)) => self.estimate = Some(size),
            Ok(Reply::Exported(path, size)) => {
                self.status = format!(
                    "Saved {} rows ({}) to {}",
                    size.rows,
                    bytes(size.bytes),
                    path.display()
                );
            }
        }
    }

    fn groups(&self) -> &[GroupInfo] {
        self.index
            .info
            .as_ref()
            .map_or(&[], |info| info.groups.as_slice())
    }

    fn request_page(&mut self, group: usize, number: u64) {
        let Some(info) = self.groups().get(group) else {
            return;
        };
        let last = info.records.div_ceil(PAGE_SIZE as u64).max(1);
        self.start(Command::Page {
            group,
            offset: (number.clamp(1, last) - 1) * PAGE_SIZE as u64,
            limit: PAGE_SIZE,
        });
    }

    fn dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        let directory = self
            .index
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_owned)
            .or_else(std::env::home_dir);
        match directory {
            Some(path) => dialog.set_directory(path),
            None => dialog,
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open MF4…").clicked()
                && let Some(path) = self
                    .dialog()
                    .add_filter("MDF 4 and candump", &["mf4", "log"])
                    .pick_file()
            {
                self.start(Command::Open(path));
            }
            if ui.button("Open log…").clicked()
                && let Some(path) = self
                    .dialog()
                    .add_filter("candump logs", &["log"])
                    .pick_file()
            {
                self.start(Command::Open(path));
            }
            if ui
                .button("Load DBC…")
                .on_hover_text(
                    "Decode raw CAN frames. Recorded signal files already contain their values.",
                )
                .clicked()
                && let Some(path) = self
                    .dialog()
                    .add_filter("CAN DBC files", &["dbc"])
                    .pick_file()
            {
                self.start(Command::Dbc(Some(path)));
            }
            if ui
                .add_enabled(self.index.dbc.is_some(), Button::new("Clear DBC"))
                .clicked()
            {
                self.start(Command::Dbc(None));
            }
            let range = self.playback.as_ref().and_then(|p| p.plot.bounds());
            if range.is_none() {
                self.csv_range = false;
            }
            if ui
                .add_enabled(self.index.path.is_some(), Button::new("Convert to CSV…"))
                .clicked()
            {
                self.start(Command::Estimate(
                    self.structured,
                    range.filter(|_| self.csv_range),
                ));
            }
            ui.checkbox(&mut self.structured, "Structured CSV")
                .on_hover_text("Chronological frames, flags, numeric values and separate units.");
            if range.is_some() {
                ui.checkbox(&mut self.csv_range, "CSV between A and B");
            }
            if let Some(path) = &self.index.dbc {
                file_label(ui, path);
            } else {
                ui.weak("No DBC loaded");
            }
        });
        if let (Some(path), Some(info)) = (&self.index.path, &self.index.info) {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} · {} {} · Started {}",
                    if info.version == "candump" {
                        "candump".into()
                    } else {
                        format!("MDF {}", info.version)
                    },
                    info.groups.len(),
                    if info.groups.len() == 1 {
                        "group"
                    } else {
                        "groups"
                    },
                    start_time(&info.start_time_ns)
                ));
                file_label(ui, path);
            });
            if let Some(clip) = &self.index.incident {
                use crate::timestamps::format_seconds;
                if let Some(first) = clip.markers.first() {
                    ui.label(format!(
                        "{} · {} s · {}",
                        clip.interface,
                        format_seconds(first.time_us),
                        first.reason
                    ));
                }
                for (show, message) in [
                    (!clip.complete, "Unfinished incident"),
                    (clip.reduced_history, "Reduced pre-trigger history"),
                    (clip.short_post, "Stopped before post-trigger deadline"),
                    (!clip.gaps.is_empty(), "Coverage gaps reported"),
                    (clip.omitted_notes > 0, "Additional notes omitted"),
                ] {
                    if show {
                        ui.colored_label(ui.visuals().warn_fg_color, message);
                    }
                }
                ui.collapsing("Incident details", |ui| {
                    ui.label(format!(
                        "{} to {} s · {} frames",
                        format_seconds(clip.start_us),
                        format_seconds(clip.end_us),
                        clip.frames
                    ));
                    egui::ScrollArea::vertical()
                        .max_height(110.)
                        .show(ui, |ui| {
                            for note in clip.markers.iter().chain(&clip.gaps) {
                                ui.label(format!(
                                    "{} s · {}",
                                    format_seconds(note.time_us),
                                    note.reason
                                ));
                            }
                        });
                });
            }
        } else {
            ui.label("Open an MF4 capture or candump .log to browse frames or signals.");
        }
    }

    fn filters(&mut self, ui: &mut Ui) {
        ui.add_enabled_ui(self.index.path.is_some(), |ui| {
            ui.horizontal(|ui| {
                if self.index.dbc.is_some() {
                    if ui.button("Filter messages…").clicked() {
                        self.picker = Some(MessagePicker::for_capture(&self.index));
                    }
                } else {
                    let field = ui.add(egui::TextEdit::singleline(&mut self.filter_text)
                        .hint_text("candump filter, e.g. 123:7FF,400:700")
                        .desired_width((ui.available_width() * 0.4).min(320.0)))
                        .on_hover_text("Use ID:MASK, ID~MASK, #ERROR_MASK, j or an interface prefix. Empty shows all frames. Stored signal groups are retained.");
                    if ui.button("Apply filter").clicked()
                        || (field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)))
                    {
                        self.start(Command::Filter(FilterSpec {
                            candump: self.filter_text.trim().to_owned(),
                            ..Default::default()
                        }));
                    }
                }
                let filter = &self.index.filter;
                let summary = if !filter.candump.is_empty() {
                    format!("Applied {} · CSV includes all groups", filter.candump)
                } else if let Some(names) = &filter.messages {
                    format!("{} types{} · CSV includes all groups", names.len(),
                        if filter.non_decoded { " + raw" } else { "" })
                } else {
                    "All messages · CSV includes all groups".into()
                };
                ui.add(Label::new(RichText::new(&summary).weak()).truncate()).on_hover_text(summary);
            });
        });
    }

    fn filter_dialog(&mut self, ctx: &Context) {
        if let Some(picker) = &mut self.picker
            && let Some(apply) = picker.show(ctx)
        {
            let picker = self.picker.take().unwrap();
            if apply {
                self.start(Command::Filter(FilterSpec {
                    messages: Some(picker.selected),
                    non_decoded: picker.non_decoded,
                    ..Default::default()
                }));
            }
        }
    }

    fn navigation(&mut self, ui: &mut Ui) {
        let groups = self.groups();
        if groups.is_empty() {
            return;
        }
        let mut group = self.page.as_ref().map_or(0, |page| page.group);
        let label = |group: &GroupInfo| {
            format!(
                "{} · {} · {} rows",
                group.name, group.description, group.records
            )
        };
        egui::ComboBox::from_id_salt("channel-group")
            .width(ui.available_width())
            .truncate()
            .selected_text(label(&groups[group]))
            .show_ui(ui, |ui| {
                for (index, info) in groups.iter().enumerate() {
                    ui.selectable_value(&mut group, index, label(info));
                }
            });
        let Some(page) = self.page.as_ref() else {
            if group != 0 || ui.button("Read group").clicked() {
                self.request_page(group, 1);
            }
            return;
        };
        if group != page.group {
            self.request_page(group, 1);
            return;
        }
        let previous = 1 + page.offset / PAGE_SIZE as u64;
        let last = page.total.div_ceil(PAGE_SIZE as u64).max(1);
        let mut number = previous;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(number > 1, Button::new("Previous"))
                .clicked()
            {
                number -= 1;
            }
            if ui.add_enabled(number < last, Button::new("Next")).clicked() {
                number += 1;
            }
            ui.label("Page");
            ui.add(
                egui::DragValue::new(&mut number)
                    .range(1..=last)
                    .update_while_editing(false),
            );
            ui.label(format!("of {last}"));
            ui.separator();
            let low = if page.rows.is_empty() {
                0
            } else {
                page.offset + 1
            };
            ui.label(format!(
                "Rows {low}–{} of {}",
                page.offset + page.rows.len() as u64,
                page.total
            ));
            let row = self.selected.and_then(|index| page.rows.get(index));
            if ui
                .add_enabled(row.is_some(), Button::new("Copy row"))
                .clicked()
                && let Some(row) = row
            {
                ui.ctx().copy_text(row.join("\t"));
            }
        });
        if number != previous {
            self.request_page(group, number);
        } else if let Some(note) = self.selected.and_then(|i| page.notes.get(i)) {
            ui.add(egui::Label::new(note).truncate())
                .on_hover_text(note);
        }
    }

    fn table(&mut self, ui: &mut Ui) {
        let Some(page) = &self.page else {
            return;
        };
        let width = ui.available_width() - ui.spacing().scroll.bar_width - 6.0;
        let mut widths = [width * 0.24, width * 0.38, width * 0.38];
        widths[0] = widths[0].max(154.);
        widths[2] = width - widths[0] - widths[1];
        let height = ui.spacing().interact_size.y.max(23.);
        ui.spacing_mut().item_spacing = egui::vec2(0., 1.);
        ui.horizontal(|ui| {
            for (title, width) in ["Time", "Name", "Value"].into_iter().zip(widths) {
                ui.add_sized([width, height], Label::new(RichText::new(title).strong()));
            }
        });
        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll
                .vertical_scroll_offset(self.selected.unwrap_or_default() as f32 * (height + 1.));
        }
        scroll.show_rows(ui, height, page.rows.len(), |ui, range| {
            for index in range {
                let selected = self.selected == Some(index);
                ui.horizontal(|ui| {
                    for (value, width) in page.rows[index].iter().zip(widths) {
                        let mut cell =
                            Button::selectable(selected, RichText::new(value).monospace())
                                .truncate();
                        if index % 2 == 1 && !selected {
                            cell = cell.fill(ui.visuals().faint_bg_color);
                        }
                        if ui
                            .add_sized([width, height], cell)
                            .on_hover_text(value)
                            .clicked()
                        {
                            self.selected = Some(index);
                            if let Some(play) = &mut self.playback
                                && let Some(event) =
                                    play.data.row(page.group, page.offset + index as u64)
                            {
                                play.select(event);
                            }
                        }
                    }
                });
            }
        });
    }

    fn export_dialog(&mut self, ctx: &Context) {
        if let Some(size) = self.estimate.take() {
            let name = self
                .index
                .path
                .as_deref()
                .and_then(Path::file_stem)
                .map(|stem| stem.to_string_lossy())
                .unwrap_or_default();
            if let Some(mut path) = self
                .dialog()
                .set_file_name(format!("{name}.csv"))
                .add_filter("CSV files", &["csv"])
                .save_file()
            {
                if path.extension().is_none() {
                    path.set_extension("csv");
                }
                self.confirm = Some(PendingExport::new(path, size));
            } else {
                self.status = "CSV export cancelled.".into();
            }
        }
        let Some(export) = &self.confirm else {
            return;
        };
        if let Some(convert) = self.confirmation.show(
            ctx,
            "mf4-convert",
            "Convert to CSV",
            &export.prompt,
            "Cancel",
            "Convert",
        ) {
            let export = self.confirm.take().unwrap();
            if convert {
                self.start(Command::Export(export.path));
            } else {
                self.status = "CSV export cancelled.".into();
            }
        }
    }
}

fn file_label(ui: &mut Ui, path: &Path) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    ui.add(Label::new(RichText::new(name.as_ref()).strong()).truncate())
        .on_hover_text(path.display().to_string());
}

fn bytes(count: u64) -> String {
    for (unit, scale) in [("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)] {
        if count >= scale {
            return format!("{:.2} {unit}", count as f64 / scale as f64);
        }
    }
    format!("{count} B")
}

fn start_time(start_time_ns: &str) -> String {
    start_time_ns
        .parse::<u64>()
        .ok()
        .and_then(|ns| chrono::DateTime::from_timestamp((ns / 1_000_000_000) as i64, 0))
        .map(|date| date.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| "unknown".into())
}
