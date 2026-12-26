//! Background stable-release checks, explicit installation and a separate restart.
//! Adapted from JacaPlan, copyright (c) 2026 Ryan Marple. See NOTICE.
mod install;
mod release;

use crate::popup::Popup;
use egui::{Context, RichText, Ui, ViewportId, mutex::Mutex};
use install::{Staged, Target};
use release::Release;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
const WINDOW: Popup = Popup::new("software-updates", [550., 510.], [375., 305.]);
const DAY: Duration = Duration::from_secs(86_400);
const RETRY: Duration = Duration::from_secs(3_600);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn bundled_notes() -> &'static str {
    include_str!("../CHANGELOG.md")
        .split("\n## ")
        .filter_map(|section| section.split_once('\n'))
        .find_map(|(version, body)| (version.trim() == VERSION).then(|| body.trim()))
        .unwrap_or_default()
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
struct Preferences {
    automatic: bool,
    skipped: Option<String>,
    remind: Option<(String, u64)>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            automatic: true,
            skipped: None,
            remind: None,
        }
    }
}

impl Preferences {
    fn hidden(&self, version: &str, at: u64) -> bool {
        self.skipped.as_deref() == Some(version)
            || self
                .remind
                .as_ref()
                .is_some_and(|(v, until)| v == version && at < *until)
    }

    fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(dir)?;
        let file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(file.as_file(), self)?;
        file.persist(path)?;
        Ok(())
    }
}

enum Outcome {
    Checked(Option<Release>),
    Verified(Staged),
}

#[derive(Default)]
struct State {
    preferences: Preferences,
    settings: Option<PathBuf>,
    settings_error: bool,
    target: Option<Target>,
    open: bool,
    blocker: Option<&'static str>,
    next_check: Option<Instant>,
    job: Option<mpsc::Receiver<Result<Outcome, String>>>,
    progress: Option<Arc<AtomicU64>>,
    release: Option<Release>,
    installed: Option<PathBuf>,
    restart: bool,
    error: Option<String>,
}

#[derive(Default)]
pub struct Updates(Arc<Mutex<State>>);

impl Updates {
    pub fn local() -> Self {
        let settings = crate::local_data::directory()
            .ok()
            .map(|dir| dir.join("updates.json"));
        let preferences = settings
            .as_ref()
            .and_then(|path| fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        Self(Arc::new(Mutex::new(State {
            preferences,
            settings,
            target: Target::current(),
            next_check: Some(Instant::now()),
            ..Default::default()
        })))
    }

    pub fn tick(&self, ctx: &Context) {
        let mut state = self.0.lock();
        state.poll(ctx);
        if state.preferences.automatic
            && state.target.is_some()
            && state.job.is_none()
            && state.installed.is_none()
            && let Some(next) = state.next_check
        {
            let wait = next.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                state.check(ctx);
            } else {
                ctx.request_repaint_after(wait);
            }
        }
    }

    pub fn open(&self, ctx: &Context, refresh: bool) {
        let mut state = self.0.lock();
        if state.open {
            WINDOW.focus(ctx);
        }
        state.open = true;
        if refresh
            || state.release.is_none() && state.next_check.is_some_and(|at| at <= Instant::now())
        {
            state.check(ctx);
        }
    }

    pub fn version_button(&self, ui: &mut Ui) {
        let state = self.0.lock();
        let available = state.available_update();
        let highlight = available.is_some() || state.installed.is_some();
        let hint = if state.installed.is_some() {
            "Update installed. Open restart options.".to_owned()
        } else if state.progress.is_some() {
            "Updating CyderVis…".into()
        } else if let Some(release) = available {
            format!(
                "CyderVis v{} is available. View release notes.",
                release.version
            )
        } else {
            "Release notes and software updates".into()
        };
        drop(state);
        let mut button =
            egui::Button::new(RichText::new(VERSION).size(12.).strong()).corner_radius(5);
        if highlight {
            button = button
                .fill(ui.visuals().selection.bg_fill)
                .stroke(ui.visuals().selection.stroke);
        }
        if ui.add(button).on_hover_text(hint).clicked() {
            self.open(ui.ctx(), false);
        }
    }

    pub fn is_open(&self) -> bool {
        self.0.lock().open
    }

    pub fn show(&self, ctx: &Context, blocker: Option<&'static str>) -> Option<PathBuf> {
        if self.is_open() {
            let mut current = self.0.lock();
            if current.blocker != blocker {
                current.blocker = blocker;
                ctx.request_repaint_of(WINDOW.id());
            }
            drop(current);
            let state = self.0.clone();
            WINDOW.show(ctx, "CyderVis updates", move |ui, close| {
                let mut state = state.lock();
                if close {
                    state.open = false;
                }
                if state.open {
                    state.poll(ui.ctx());
                    state.content(ui, blocker);
                }
                state.open
            });
        }
        let mut state = self.0.lock();
        if std::mem::take(&mut state.restart) && blocker.is_none() {
            return state.installed.clone();
        }
        None
    }

    pub fn restart_failed(&self, ctx: &Context) {
        self.0.lock().error = Some("Could not restart. Reopen CyderVis manually.".into());
        ctx.request_repaint_of(WINDOW.id());
    }
}

impl State {
    fn available_update(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| {
            r.newer
                && self.installed.is_none()
                && !self.preferences.hidden(&r.version.to_string(), now())
        })
    }

    fn persist(&mut self, ctx: &Context) {
        self.settings_error = self
            .settings
            .as_ref()
            .is_none_or(|p| self.preferences.save(p).is_err());
        ctx.request_repaint_of(ViewportId::ROOT);
    }

    fn start(
        &mut self,
        ctx: &Context,
        task: impl FnOnce() -> anyhow::Result<Outcome> + Send + 'static,
    ) {
        let (send, recv) = mpsc::channel();
        self.error = None;
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("cydervis-update".into())
            .spawn(move || {
                let result = task().map_err(|e| format!("{e:#}"));
                if send.send(result).is_ok() {
                    wake.request_repaint_of(ViewportId::ROOT);
                }
            });
        if spawned.is_ok() {
            self.job = Some(recv);
        } else {
            self.error = Some("Could not start the update worker.".into());
            self.progress = None;
            self.next_check = Some(Instant::now() + RETRY);
            ctx.request_repaint_after_for(RETRY, ViewportId::ROOT);
        }
    }

    fn check(&mut self, ctx: &Context) {
        if self.job.is_none() && self.installed.is_none() {
            self.start(ctx, || release::check().map(Outcome::Checked));
        }
    }

    fn poll(&mut self, ctx: &Context) {
        let Some(job) = &self.job else { return };
        let result = match job.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("The update worker stopped.".into()),
            Ok(result) => result,
        };
        self.job = None;
        self.progress = None;
        self.next_check = Some(Instant::now() + if result.is_ok() { DAY } else { RETRY });
        match result {
            Ok(Outcome::Checked(release)) => self.release = release,
            Ok(Outcome::Verified(file)) => match file.install() {
                Ok(exe) => self.installed = Some(exe),
                Err(error) => self.error = Some(format!("{error:#}")),
            },
            Err(error) => self.error = Some(error),
        }
        ctx.request_repaint_of(ViewportId::ROOT);
        if self.open {
            ctx.request_repaint_of(WINDOW.id());
        }
    }

    fn offer(&mut self, ui: &mut Ui) {
        let Some(release) = self.release.as_ref().filter(|r| r.newer) else {
            if self.error.is_none() {
                ui.label(if self.release.is_some() {
                    "CyderVis is up to date."
                } else {
                    "No newer stable release is available."
                });
            }
            return;
        };
        let version = release.version.to_string();
        ui.strong(format!("CyderVis v{version} is available"));
        let mut install = false;
        ui.horizontal_wrapped(|ui| {
            if self.target.is_some() && release.package.is_some() {
                install = ui.button("Update now").clicked();
            }
            ui.hyperlink_to("View release on GitHub", &release.page);
        });
        if self.target.is_some() && release.package.is_none() {
            ui.label("No signed download is available for this platform.");
        }
        if install
            && let (Some(target), Some(package)) = (self.target.clone(), release.package.clone())
        {
            let progress = Arc::new(AtomicU64::new(0));
            self.progress = Some(progress.clone());
            self.start(ui.ctx(), move || {
                target.prepare(&package, &progress).map(Outcome::Verified)
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let later = ui
                .button("Remind me later")
                .on_hover_text("Remind me in three days")
                .clicked();
            if later || ui.button("Skip this version").clicked() {
                self.preferences.remind =
                    later.then(|| (version.clone(), now() + 3 * DAY.as_secs()));
                self.preferences.skipped = (!later).then_some(version);
                self.persist(ui.ctx());
                self.open = self.settings_error;
            }
        });
    }

    fn status(&mut self, ui: &mut Ui, blocker: Option<&str>) {
        if self.target.is_some() {
            if ui
                .checkbox(
                    &mut self.preferences.automatic,
                    "Check for updates automatically",
                )
                .changed()
            {
                self.persist(ui.ctx());
            }
        } else {
            ui.label("This installation supports manual checks. Use your installer or package manager to upgrade.");
        }
        if self.settings_error {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Could not save update preferences. Changes apply to this session only.",
            );
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if let Some(progress) = &self.progress {
            if let Some(package) = self.release.as_ref().and_then(|r| r.package.as_ref()) {
                ui.label("Downloading and verifying the update…");
                let fraction = progress.load(Ordering::Relaxed) as f32 / package.binary.size as f32;
                ui.add(egui::ProgressBar::new(fraction).show_percentage());
                ui.ctx().request_repaint_after(Duration::from_millis(150));
            }
        } else if self.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Checking for updates…");
            });
        } else if self.installed.is_some() {
            ui.strong("Update installed");
            ui.label("The new version will run the next time you open CyderVis.");
            if let Some(reason) = blocker {
                ui.label(reason);
            } else {
                ui.label("Restarting clears receive history and unsaved transmit rows.");
                if ui.button("Restart now").clicked() {
                    self.restart = true;
                    ui.ctx().request_repaint_of(ViewportId::ROOT);
                }
            }
        } else {
            self.offer(ui);
        }
    }

    fn notes(&self, ui: &mut Ui) {
        let (version, notes) = match &self.release {
            Some(r) if r.newer || !r.notes.trim().is_empty() => {
                (format!("v{}", r.version), r.notes.trim())
            }
            _ => (VERSION.to_string(), bundled_notes()),
        };
        ui.strong(format!("Release notes   {version}"));
        if notes.is_empty() {
            ui.weak("No notes were provided for this release.");
        }
        for line in notes.lines() {
            if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
                ui.horizontal_top(|ui| {
                    ui.label("•");
                    ui.add(egui::Label::new(item).wrap().selectable(true));
                });
            } else if line.starts_with('#') {
                ui.strong(line.trim_start_matches('#').trim());
            } else if !line.is_empty() {
                ui.add(egui::Label::new(line).wrap().selectable(true));
            }
        }
    }

    fn content(&mut self, ui: &mut Ui, blocker: Option<&str>) {
        ui.heading("CyderVis updates");
        ui.weak(format!("Running version {VERSION}"));
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height((ui.available_height() - 50.).max(110.))
            .show(ui, |ui| {
                self.status(ui, blocker);
                ui.separator();
                self.notes(ui);
            });
        ui.separator();
        ui.horizontal(|ui| {
            if self.installed.is_none()
                && ui
                    .add_enabled(self.job.is_none(), egui::Button::new("Check now"))
                    .clicked()
            {
                self.check(ui.ctx());
            }
            ui.hyperlink_to(
                "All releases",
                concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"),
            );
            if ui.button("Close").clicked() {
                self.open = false;
            }
        });
    }
}

#[cfg(test)]
mod tests;
