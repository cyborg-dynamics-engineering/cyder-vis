use super::{Browser, Command, PAGE_SIZE};
use crate::{lanes::View, recording::replay::Replay};
use egui::Ui;
use std::time::{Duration, Instant};

pub(super) struct Playback {
    pub data: Replay,
    pub cursor: usize,
    pub plot: View,
    pub running: Option<(Instant, i64)>,
}

impl Playback {
    pub fn new(data: Replay) -> Self {
        let mut plot = View::default();
        plot.playhead = Some(data.range().0);
        Self {
            data,
            plot,
            cursor: 0,
            running: None,
        }
    }
    pub fn select(&mut self, n: usize) {
        self.cursor = n;
        self.running = None;
        self.plot.focus(self.data.events[n].us);
    }
    pub fn play(&mut self, now: Instant) -> Option<usize> {
        let (start, at) = self.running?;
        let time = at.saturating_add(now.saturating_duration_since(start).as_micros() as i64);
        let n = self
            .data
            .events
            .partition_point(|e| e.us <= time)
            .saturating_sub(1);
        if n + 1 == self.data.events.len() {
            self.running = None;
        }
        self.plot.playhead = Some(time.min(self.data.range().1));
        (self.cursor != n).then_some(n)
    }
}

impl Browser {
    pub(super) fn show_event(&mut self, n: usize) {
        let Some(play) = &mut self.playback else {
            return;
        };
        play.cursor = n;
        let e = play.data.events[n];
        let page = e.first / PAGE_SIZE as u64;
        let row = (e.first % PAGE_SIZE as u64) as usize;
        if self
            .page
            .as_ref()
            .is_some_and(|p| p.group == e.group && p.offset == page * PAGE_SIZE as u64)
        {
            self.selected = Some(row);
            self.reset_scroll = true;
        } else {
            self.seek_row = Some(row);
            self.request_page(e.group, page + 1);
        }
    }

    pub(super) fn playback_ui(&mut self, ui: &mut Ui) {
        let play = self.playback.as_mut().unwrap();
        let mut go = None;
        let mut close = false;
        let mut save = None;
        let mut probe = false;
        let (start, end) = play.data.range();
        let e = play.data.events[play.cursor];
        ui.horizontal_wrapped(|ui| {
            if ui.button("Close timeline").clicked() {
                close = true;
            }
            if ui.button("Step back").clicked() {
                go = Some(play.cursor.saturating_sub(1));
            }
            if ui
                .button(if play.running.is_some() {
                    "Pause replay"
                } else {
                    "Play"
                })
                .clicked()
                && play.running.take().is_none()
            {
                let at = if play.cursor + 1 == play.data.events.len() {
                    start
                } else {
                    e.us
                };
                play.running = Some((Instant::now(), at));
            }
            if ui.button("Step forward").clicked() {
                go = Some((play.cursor + 1).min(play.data.events.len() - 1));
            }
            let mut time = e.us;
            if ui
                .add(
                    egui::DragValue::new(&mut time)
                        .prefix("Seek ")
                        .suffix(" µs")
                        .range(start..=end)
                        .update_while_editing(false),
                )
                .changed()
            {
                go = Some(play.data.seek(time));
            }
            if let Some(clip) = &self.index.incident {
                egui::ComboBox::from_id_salt("timeline events")
                    .selected_text("Events")
                    .show_ui(ui, |ui| {
                        for m in clip.markers.iter().chain(&clip.gaps) {
                            if ui
                                .selectable_label(false, format!("{} µs · {}", m.time_us, m.reason))
                                .clicked()
                            {
                                go = Some(play.data.seek(m.time_us as i64));
                            }
                        }
                    });
            }
            if ui
                .button("Mark event")
                .on_hover_text("Set the next cursor to the exact event timestamp.")
                .clicked()
            {
                play.plot.event(e.us);
            }
            if let Some(range) = play.plot.bounds()
                && ui.button("Save A–B MF4…").clicked()
            {
                save = Some(range);
            }
            probe = ui.button("Inspect bits…").clicked();
            ui.weak(format!(
                "Event {} of {} · group {} record {} · read only",
                play.cursor + 1,
                play.data.events.len(),
                e.group + 1,
                e.index + 1
            ));
        });
        if play.data.lanes.is_empty() {
            ui.weak("Inspect bits to preview a raw field or load a DBC to plot named signals.");
            if let Some((a, b)) = play.plot.bounds() {
                ui.label(format!("A–B    {a} to {b} µs · {} µs", b - a));
            }
        } else {
            let height = (ui.available_height() * 0.59).clamp(156., 350.);
            ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
                if let Some(p) = play.plot.ui(ui, &play.data.lanes, (start, end)) {
                    go = p.source.map(|n| n as usize);
                }
            });
        }
        if close {
            self.playback = None;
            return;
        }
        if probe {
            play.running = None;
            self.start(Command::Probe(e));
        } else if let Some(range) = save {
            play.running = None;
            if let Some(mut path) = self
                .dialog()
                .add_filter("MF4 slice", &["mf4"])
                .set_file_name("slice.mf4")
                .save_file()
            {
                if path.extension().is_none() {
                    path.set_extension("mf4");
                }
                self.start(Command::Slice(path, range));
            }
        } else if let Some(n) = go {
            play.select(n);
            self.show_event(n);
        } else if play.running.is_some() && ui.is_enabled() {
            ui.ctx().request_repaint_after(Duration::from_millis(30));
            if let Some(n) = play.play(Instant::now()) {
                self.show_event(n);
            }
        }
    }
}
