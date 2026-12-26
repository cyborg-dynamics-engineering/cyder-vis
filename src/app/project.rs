//! Portable, offline project snapshots. Build and validate a replacement before
//! exchanging any live state. Adapter discovery and local preferences stay put.
use super::*;
use crate::{engine::Id, incident::Config, live::Layout, timing::Rule, transmit::Template};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::Path,
};

const VERSION: u32 = 1;
const MAX_SIZE: u64 = 4 * 1024 * 1024;
mod bundle;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct State {
    path: Option<PathBuf>,
    warning: Option<String>,
    watches: BTreeMap<String, Selection>,
    watch_name: String,
    include: std::collections::HashSet<PathBuf>,
    pub panel: f32,
    pub split: Option<Split>,
    pending: Option<(Document, Option<PathBuf>)>,
    pub(super) example: bool,
    confirmation: Confirm,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    #[serde(default = "first_bus")]
    bus: u8,
    path: String,
    version: String,
    sha256: String,
}

fn first_bus() -> u8 {
    1
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    #[serde(default = "first_bus")]
    bus: u8,
    #[serde(default)]
    additional: Vec<Reference>,
    #[serde(default)]
    resolutions: Vec<((u8, u32), Option<usize>)>,
    version: u32,
    dbc: Option<Reference>,
    watches: BTreeMap<String, Selection>,
    selection: Selection,
    trace: String,
    #[serde(default)]
    filters: Option<filters::Library>,
    capacity: usize,
    layout: Layout,
    tab: Tab,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    split: Option<Split>,
    window: [f32; 2],
    panel: f32,
    scope: Scope,
    epoch: Epoch,
    mode: i32,
    mf4: bool,
    expectations: Vec<(Id, Option<Rule>)>,
    triggers: Config,
    templates: Vec<Template>,
}

fn relative(base: &Path, path: &Path) -> Result<String, String> {
    let base = base.canonicalize().map_err(|e| e.to_string())?;
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let common = base
        .ancestors()
        .find(|p| path.starts_with(p))
        .ok_or("DBC is on a different drive. Export a portable copy instead.")?;
    let mut name = "../".repeat(base.strip_prefix(common).unwrap().components().count());
    name.push_str(
        path.strip_prefix(common)
            .unwrap()
            .to_str()
            .ok_or("DBC path is not valid Unicode.")?,
    );
    Ok(name.replace('\\', "/"))
}
fn resolve(base: &Path, name: &str) -> Result<PathBuf, String> {
    let value = name.replace('\\', "/");
    if value.starts_with('/')
        || value.contains(':')
        || value.contains('\0')
        || !value.to_ascii_lowercase().ends_with(".dbc")
    {
        return Err("The project must use a relative .dbc reference.".into());
    }
    Ok(base.join(value))
}

// Version 1 projects could point either pane at the retired device inspector.
// Keep all other settings and tabs. A former top-level inspector opens Receive.
fn migrate_legacy_tabs(value: &mut serde_json::Value) {
    let Some(project) = value.as_object_mut() else {
        return;
    };
    project.remove("imu");
    let top = project.get("tab").is_some_and(|t| t == "Imu");
    if top {
        project.insert("tab".into(), "Receive".into());
    }
    let Some(split) = project.get_mut("split") else {
        return;
    };
    let Some(tabs) = split.get_mut("tabs").and_then(|v| v.as_array_mut()) else {
        return;
    };
    let original_len = tabs.len();
    tabs.retain(|t| t != "Imu" && !(top && t == "Receive"));
    if original_len != tabs.len() {
        let Some(first) = tabs.first().cloned() else {
            project.remove("split");
            return;
        };
        if split["active"] == "Imu" || (top && split["active"] == "Receive") {
            split["active"] = first;
        }
    }
}

fn read_project(path: &Path) -> Result<Project, String> {
    read_settings(path, false)
}
fn read_settings(path: &Path, record_only: bool) -> Result<Project, String> {
    let mut data = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_SIZE + 1).read_to_end(&mut data))
        .map_err(|e| format!("Cannot read project: {e}"))?;
    if data.len() as u64 > MAX_SIZE {
        return Err("The project exceeds 4 MiB.".into());
    }
    let value: serde_json::Value =
        serde_json::from_slice(&data).map_err(|e| format!("Malformed project: {e}"))?;
    parse_settings(value, path, record_only)
}

fn parse_settings(
    mut value: serde_json::Value,
    path: &Path,
    record_only: bool,
) -> Result<Project, String> {
    if value.get("version").and_then(|v| v.as_u64()) != Some(u64::from(VERSION)) {
        return Err("Unsupported project version. Open a CyderVis version 1 project.".into());
    }
    migrate_legacy_tabs(&mut value);
    if record_only {
        value["templates"] = serde_json::json!([]);
    }
    let p: Project =
        serde_json::from_value(value).map_err(|e| format!("Invalid project settings: {e}"))?;
    if !record_only {
        workspace::validate(p.tab, p.split.as_ref())?;
    }
    if let Some(filters) = &p.filters {
        filters.validate(&p.trace)?;
    }
    p.triggers.validate_bounds()?;
    crate::trace_filter::TraceFilter::parse(&p.trace)?;
    if !(0..=2).contains(&p.mode)
        || !(1..=crate::history::MAX_LIMIT).contains(&p.capacity)
        || !(1.0..=32768.).contains(&p.panel)
        || p.window.iter().any(|v| !(1.0..=32768.).contains(v))
        || p.watches.len() > 256
        || p.watches
            .keys()
            .any(|name| name.is_empty() || name.len() > 128)
    {
        return Err("Invalid project layout, watchlist or recording mode.".into());
    }
    if !(1..=2).contains(&p.bus)
        || p.additional.len() >= 64
        || p.dbc.is_none() && !p.additional.is_empty()
    {
        return Err("Invalid database assignments.".into());
    }
    for link in p.dbc.iter().chain(&p.additional) {
        if !(1..=2).contains(&link.bus) {
            return Err("Invalid database bus.".into());
        }
        resolve(path.parent().unwrap_or(Path::new(".")), &link.path)?;
        if link.sha256.len() != 64 || !link.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Invalid DBC fingerprint.".into());
        }
    }
    Ok(p)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Destination {
    Linked,
    Portable,
    Workspace,
}

struct BusRef<'a> {
    engine: &'a Engine,
    live: &'a Live,
    trace: &'a Trace,
    tx: &'a Transmit,
    tab: Tab,
    project: &'a State,
}

impl App {
    fn snapshot(&self, ctx: &Context, base: &Path, portable: bool) -> Result<Project, String> {
        self.snapshot_for(
            ctx,
            base,
            if portable {
                Destination::Portable
            } else {
                Destination::Linked
            },
            None,
        )
    }

    fn snapshot_for(
        &self,
        ctx: &Context,
        base: &Path,
        destination: Destination,
        peer: Option<&dual::Other>,
    ) -> Result<Project, String> {
        let bus = match peer {
            Some(b) => BusRef {
                engine: &b.engine,
                live: &b.live,
                trace: &b.trace,
                tx: &b.tx,
                tab: b.tab,
                project: &b.project,
            },
            None => BusRef {
                engine: &self.engine,
                live: &self.live,
                trace: &self.trace,
                tx: &self.tx,
                tab: self.tab,
                project: &self.project,
            },
        };
        let map = &bus.engine.databases;
        let mut links = Vec::new();
        for (i, ((bus, path), parser)) in map.draft.files.iter().zip(&map.files).enumerate() {
            let mut name = if destination != Destination::Linked {
                path.file_name()
                    .and_then(|f| f.to_str())
                    .ok_or("Invalid DBC file name.")?
                    .to_owned()
            } else {
                relative(base, path)?
            };
            if destination == Destination::Portable && map.files.len() > 1 {
                name = format!("{}-{name}", i + 1);
            }
            links.push(Reference {
                bus: *bus,
                path: name,
                version: parser.dbc().unwrap().version.0.clone(),
                sha256: parser.digest.clone(),
            });
        }
        let mut links = links.into_iter();
        let size = ctx
            .input(|i| i.viewport().inner_rect.map(|r| r.size()))
            .unwrap_or_else(|| ctx.screen_rect().size());
        // Workspaces carry interface presets, while a project follows the
        // adapter explicitly selected on the destination machine.
        let (trace, library) = if destination == Destination::Workspace {
            (bus.trace.applied.clone(), bus.trace.filters.library.clone())
        } else {
            (
                filters::portable(&bus.trace.applied),
                bus.trace.filters.library.portable(),
            )
        };

        Ok(Project {
            version: VERSION,
            dbc: links.next(),
            additional: links.collect(),
            bus: map.draft.active,
            resolutions: map
                .draft
                .choices
                .iter()
                .map(|(&key, &choice)| (key, choice))
                .collect(),
            watches: bus.project.watches.clone(),
            selection: bus.engine.selection(),
            trace,
            filters: Some(library),
            capacity: bus.engine.history_limit,
            layout: bus.live.layout(),
            tab: bus.tab,
            split: bus.project.split.clone(),
            window: [size.x.clamp(760., 32768.), size.y.clamp(560., 32768.)],
            panel: bus.project.panel.max(170.),
            scope: bus.engine.recording_scope,
            epoch: bus.engine.timeline.epoch,
            mode: bus.trace.mode,
            mf4: bus.trace.mf4,
            expectations: bus.engine.expectations(),
            triggers: bus.trace.triggers.clone(),
            templates: bus.tx.templates(),
        })
    }

    fn save_project(
        &self,
        ctx: &Context,
        path: &Path,
        portable: Option<bool>,
    ) -> Result<(), String> {
        let base = path.parent().ok_or("Choose a project folder.")?;
        if path
            .extension()
            .is_none_or(|s| !s.eq_ignore_ascii_case("cydervis"))
        {
            return Err("Choose a .cydervis project file.".into());
        }
        let project = self.snapshot(ctx, base, portable.is_some())?;
        let bytes = serde_json::to_vec_pretty(&project).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_SIZE {
            return Err("Project exceeds 4 MiB.".into());
        }
        let mut out = tempfile::NamedTempFile::new_in(base).map_err(|e| e.to_string())?;
        out.write_all(&bytes)
            .and_then(|_| out.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        // Validate the serialized form too. An invalid draft must never
        // replace a previous working project.
        read_project(out.path())?;
        if portable.is_some() {
            let mut created = Vec::new();
            let result = (|| {
                for (link, (_, original)) in project
                    .dbc
                    .iter()
                    .chain(&project.additional)
                    .zip(&self.engine.databases.draft.files)
                {
                    if portable != Some(true) && !self.project.include.contains(original) {
                        continue;
                    }
                    let dest = resolve(base, &link.path)?;
                    let mut copy =
                        tempfile::NamedTempFile::new_in(base).map_err(|e| e.to_string())?;
                    let mut input = fs::File::open(original).map_err(|e| e.to_string())?;
                    std::io::copy(&mut input, &mut copy).map_err(|e| e.to_string())?;
                    let mut parser = crate::can_parser::CanParser::new();
                    parser
                        .open_dbc(copy.path().to_string_lossy().into_owned())
                        .map_err(|e| format!("Invalid linked DBC: {e}"))?;
                    if parser.digest != link.sha256 {
                        return Err(format!(
                            "{} changed. Review it before exporting.",
                            link.path
                        ));
                    }
                    copy.persist_noclobber(&dest)
                        .map_err(|e| format!("Choose a new destination for {}: {e}", link.path))?;
                    created.push(dest);
                }
                out.persist_noclobber(path)
                    .map_err(|e| format!("Choose a new project destination: {e}"))?;
                Ok(())
            })();
            if result.is_err() {
                for p in created {
                    let _ = fs::remove_file(p);
                }
            }
            result?;
        } else {
            out.persist(path)
                .map_err(|e| format!("Could not save project: {e}"))?;
        }
        Ok(())
    }

    pub(super) fn open_project(
        &mut self,
        ctx: &Context,
        path: PathBuf,
        relink: Option<PathBuf>,
    ) -> Result<(), String> {
        if self.other.is_some() {
            return Err("Return to single bus mode before opening a project.".into());
        }
        if self.engine.connected().is_some() || self.engine.recording || self.picker.is_some() {
            return Err("Finish filtering and disconnect before opening a project.".into());
        }
        let p = read_project(&path)?;
        let window = p.window;
        let ready = self.prepare_project(p, path, relink)?;
        self.install_project(ctx, ready, window);
        Ok(())
    }

    fn prepare_project(
        &self,
        p: Project,
        path: PathBuf,
        relink: Option<PathBuf>,
    ) -> Result<dual::Other, String> {
        let mut engine = Engine::new().map_err(|e| e.to_string())?;
        let mut warning = None;
        let mut mapping = super::databases::Editor::default();
        let mut draft = crate::databases::Draft {
            active: p.bus,
            choices: p.resolutions.iter().copied().collect(),
            ..Default::default()
        };
        let links = p.dbc.iter().chain(&p.additional);
        for (i, link) in links.clone().enumerate() {
            let local = resolve(path.parent().unwrap(), &link.path)?;
            draft.files.push((
                link.bus,
                if i == 0 {
                    relink.clone().unwrap_or(local)
                } else {
                    local
                },
            ));
        }
        match draft.stage().and_then(|stage| stage.finish()) {
            Ok(map) => {
                let changes: Vec<_> = links
                    .zip(&map.files)
                    .filter(|(link, parser)| link.sha256 != parser.digest)
                    .map(|(link, _)| {
                        format!(
                            "Changed DBC {}. Expected version {} and fingerprint {}.",
                            link.path, link.version, link.sha256
                        )
                    })
                    .collect();
                if changes.is_empty() {
                    if map.draft.choices.len() != p.resolutions.len() {
                        return Err("Invalid saved conflict choices.".into());
                    }
                    engine.apply_map(map)?;
                } else {
                    warning = Some(changes.join("\n"));
                }
            }
            Err(e) => warning = Some(format!("Missing, invalid or conflicting DBC. {e}")),
        }
        let changed = warning.is_some();
        if changed {
            mapping.edit(draft);
        }
        if !changed && engine.parser.dbc().is_some() {
            for watch in p.watches.values() {
                engine.select_messages(watch.clone())?;
            }
            engine.select_messages(p.selection)?;
        }
        engine.resize_history(p.capacity);
        engine.set_epoch(p.epoch);
        engine.recording_scope = p.scope;
        engine.load_expectations(p.expectations)?;
        let mut trace = Trace::new();
        trace.directory.clone_from(&self.trace.directory);
        trace.filter.clone_from(&p.trace);
        trace.applied = p.trace;
        if let Some(library) = p.filters {
            trace.restore_filters(&mut engine, library)?;
        } else {
            engine.filter_trace(&trace.applied)?;
            trace.inherit_filters(&self.trace);
        }
        trace.triggers = p.triggers;
        if changed {
            trace.triggers.level = None;
        }
        trace.mode = p.mode;
        trace.mf4 = p.mf4;
        let live = Live::restore(&mut engine, p.layout, changed)?;
        let tx = Transmit::restore(&mut engine, p.templates, changed)?;
        let project = State {
            path: Some(path),
            split: p.split,
            panel: p.panel,
            watches: if changed { BTreeMap::new() } else { p.watches },
            warning,
            ..Default::default()
        };
        Ok(dual::Other {
            engine,
            live,
            tx,
            trace,
            mapping,
            project,
            tab: p.tab,
        })
    }

    fn install_project(&mut self, ctx: &Context, ready: dual::Other, window: [f32; 2]) {
        self.engine.replace_offline(ready.engine);
        self.mapping = ready.mapping;
        self.tx = ready.tx;
        self.trace = ready.trace;
        self.live = ready.live;
        self.tab = ready.tab;
        self.project = ready.project;
        self.dragging_tab = None;
        self.probe = Default::default();
        if self.project.warning.is_some() {
            self.activate(Tab::Dbc);
        }
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(
            window[0].max(760.),
            window[1].max(560.),
        )));
    }

    pub(super) fn load_document(
        &mut self,
        ctx: &Context,
        document: Document,
        relink: Option<PathBuf>,
    ) {
        let result = match document {
            Document::Project(path) => self.open_project(ctx, path, relink),
            Document::Workspace(path) => crate::local_data::directory()
                .and_then(|root| self.load_workspace(ctx, &path, &root)),
            Document::Example => {
                crate::local_data::directory().and_then(|root| self.open_example(ctx, &root))
            }
        };
        if let Err(message) = result {
            self.engine.error(message);
        }
    }

    pub(super) fn choose_project(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("CyderVis project", &["cydervis"])
            .pick_file()
        {
            self.project.pending = Some((Document::Project(path), None));
        }
    }

    pub(super) fn example_button(&mut self, ui: &mut Ui) -> bool {
        let clicked = ui
            .button("Try dashboard example")
            .on_hover_text("Open a simulated dashboard and trace offline. No CAN adapter needed.")
            .clicked();
        if clicked {
            self.project.pending = Some((Document::Example, None));
        }
        clicked
    }

    pub(super) fn project_menu(&mut self, ui: &mut Ui) {
        if self.example_button(ui) {
            ui.close();
        }
        self.workspace_menu(ui);
        ui.separator();
        if ui.button("Open project…").clicked() {
            ui.close();
            self.choose_project();
        }
        if ui.button("Save project as…").clicked() {
            ui.close();
            if let Some(mut path) = rfd::FileDialog::new()
                .set_file_name("bench.cydervis")
                .add_filter("CyderVis project", &["cydervis"])
                .save_file()
            {
                if path.extension().is_none() {
                    path.set_extension("cydervis");
                }
                match self.save_project(ui.ctx(), &path, None) {
                    Ok(()) => self.project.path = Some(path),
                    Err(e) => self.engine.error(e),
                }
            }
        }
        ui.menu_button("Export portable copy", |ui| {
            ui.weak("Include only selected files. Choose an empty folder.");
            let mut shown = std::collections::HashSet::new();
            for (_, path) in &self.engine.databases.draft.files {
                if !shown.insert(path) {
                    continue;
                }
                let mut include = self.project.include.contains(path);
                if ui
                    .checkbox(&mut include, path.display().to_string())
                    .changed()
                {
                    if include {
                        self.project.include.insert(path.clone());
                    } else {
                        self.project.include.remove(path);
                    }
                }
            }
            if ui.button("Choose folder…").clicked() {
                ui.close();
                if let Some(dir) = rfd::FileDialog::new().pick_folder()
                    && let Err(e) =
                        self.save_project(ui.ctx(), &dir.join("bench.cydervis"), Some(false))
                {
                    self.engine.error(e);
                }
            }
        });
    }
    pub(super) fn project_dialog(&mut self, ctx: &Context) {
        let title = match &self.project.pending {
            Some((Document::Workspace(_), _)) => "Load workspace",
            Some(_) => "Open project",
            None => return,
        };
        let warning = "Replace the offline layout, dashboards, filters and transmit drafts? \
                       Interfaces stay disconnected and sends remain disarmed.";
        if let Some(open) =
            self.project
                .confirmation
                .show(ctx, "open-project", title, warning, "Cancel", "Open")
        {
            let (document, relink) = self.project.pending.take().unwrap();
            if open {
                self.load_document(ctx, document, relink);
            }
        }
    }

    pub(super) fn project_panel(&mut self, ui: &mut Ui) {
        if let Some(path) = &self.project.path {
            ui.label(format!(
                "Project · {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
            if let Some(warning) = &self.project.warning {
                ui.colored_label(ui.visuals().warn_fg_color, warning);
                ui.label("DBC transmit templates are invalid. Relink the original file to restore saved views.");
                if ui.button("Relink first DBC and reopen…").clicked()
                    && let Some(file) = rfd::FileDialog::new()
                        .add_filter("DBC", &["dbc"])
                        .pick_file()
                {
                    self.project.pending = Some((Document::Project(path.clone()), Some(file)));
                }
            }
        }
        if self.engine.parser.dbc().is_some() {
            ui.collapsing("Message watchlists", |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.project.watch_name)
                            .hint_text("Watchlist name"),
                    );
                    let name = self.project.watch_name.trim();
                    if ui
                        .add_enabled(
                            !name.is_empty()
                                && name.len() <= 128
                                && self.project.watches.len() < 256,
                            Button::new("Save current selection"),
                        )
                        .clicked()
                    {
                        self.project
                            .watches
                            .insert(name.to_string(), self.engine.selection());
                    }
                });
                let mut remove = None;
                for (name, selection) in &self.project.watches {
                    ui.horizontal(|ui| {
                        if ui.button(name).clicked()
                            && let Err(e) = self.engine.select_messages(selection.clone())
                        {
                            self.engine.error(e);
                        }
                        if ui.button("Remove").clicked() {
                            remove = Some(name.clone());
                        }
                    });
                }
                if let Some(name) = remove {
                    self.project.watches.remove(&name);
                }
            });
        }
    }
}

pub(crate) struct RecordingProfile {
    pub parser: crate::can_parser::CanParser,
    pub trace: String,
    pub selection: Selection,
    pub triggers: Config,
    pub scope: Scope,
    pub epoch: Epoch,
    pub mode: i32,
    pub format: &'static str,
    pub expectations: Vec<(Id, Option<Rule>)>,
}
pub(crate) fn recording_profile(path: &Path) -> Result<RecordingProfile, String> {
    let p = read_settings(path, true)?;
    let mut draft = crate::databases::Draft {
        active: p.bus,
        choices: p.resolutions.iter().copied().collect(),
        ..Default::default()
    };
    let links = p.dbc.iter().chain(&p.additional);
    for link in links.clone() {
        draft.files.push((
            link.bus,
            resolve(path.parent().unwrap_or(Path::new(".")), &link.path)?,
        ));
    }
    let map = draft.stage()?.finish()?;
    if map.draft.choices.len() != p.resolutions.len() {
        return Err("Invalid saved conflict choices.".into());
    }
    for (link, parser) in links.zip(&map.files) {
        if parser.digest != link.sha256 {
            return Err(format!(
                "Changed DBC {}. Update the project first.",
                link.path
            ));
        }
    }
    let parser = map.parser();
    if parser.dbc().is_none()
        && (p.mode != 0 || p.selection.messages.is_some() || !p.selection.non_decoded)
    {
        return Err("A database is required for these recording rules.".into());
    }
    Ok(RecordingProfile {
        parser,
        trace: p.trace,
        selection: p.selection,
        triggers: p.triggers,
        scope: p.scope,
        epoch: p.epoch,
        mode: p.mode,
        format: if p.mf4 { "mf4" } else { "csv" },
        expectations: p.expectations,
    })
}
