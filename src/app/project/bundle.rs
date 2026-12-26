//! A workspace carries the project for each bus and exact copies of the DBCs.
//! On import the file cannot choose filesystem destinations or start devices.
use super::*;
use crate::can_parser::{dbc_digest, sha256};
use crate::interfaces::Configuration;
use base64::{Engine as _, engine::general_purpose::STANDARD};

const WORKSPACE_LIMIT: usize = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Workspace {
    version: u32,
    interfaces: Configuration,
    focused: u8,
    primary: Bus,
    secondary: Option<Bus>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bus {
    project: serde_json::Value,
    databases: Vec<String>,
}

fn limited_read(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("Cannot read {}. {e}", path.display()))?;
    if bytes.len() > limit {
        return Err("Workspace exceeds the 64 MiB limit.".into());
    }
    Ok(bytes)
}

impl App {
    pub(in crate::app) fn choose_workspace(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("CyderVis workspace", &["cyderworkspace"])
            .pick_file()
        {
            self.project.pending = Some((Document::Workspace(path), None));
        }
    }

    pub(super) fn workspace_menu(&mut self, ui: &mut Ui) {
        if ui.button("Load workspace…").clicked() {
            ui.close();
            self.choose_workspace();
        }
        let tip = "Includes all dashboards, saved filters, interface settings, transmit drafts and \
                   linked DBC files from both buses. Share only with authorised recipients.";
        if ui.button("Export workspace…").on_hover_text(tip).clicked() {
            ui.close();
            if let Some(mut path) = rfd::FileDialog::new()
                .set_file_name("bench.cyderworkspace")
                .add_filter("CyderVis workspace", &["cyderworkspace"])
                .save_file()
            {
                if path.extension().is_none() {
                    path.set_extension("cyderworkspace");
                }
                if let Err(e) = self.export_workspace(ui.ctx(), &path) {
                    self.engine.error(e);
                }
            }
        }
    }

    fn bundle_bus(
        &self,
        ctx: &Context,
        base: &Path,
        other: Option<&dual::Other>,
        remaining: &mut usize,
    ) -> Result<Bus, String> {
        let (engine, state) =
            other.map_or((&self.engine, &self.project), |b| (&b.engine, &b.project));
        if state.warning.is_some() {
            return Err(
                "Resolve the missing or changed databases before exporting a workspace.".into(),
            );
        }
        let project = self.snapshot_for(ctx, base, Destination::Workspace, other)?;

        let mut databases = vec![];
        for (reference, (_, source)) in project
            .dbc
            .iter()
            .chain(&project.additional)
            .zip(&engine.databases.draft.files)
        {
            let data = limited_read(source, *remaining)?;
            let text = crate::can_parser::decode_dbc(&data);
            let digest = dbc_digest(&text);
            if digest != reference.sha256 {
                return Err(format!(
                    "{} has changed. Reload the database before exporting.",
                    source.display()
                ));
            }
            let encoded = STANDARD.encode(data);
            *remaining = remaining
                .checked_sub(encoded.len())
                .ok_or("Workspace exceeds 64 MiB.")?;
            databases.push(encoded);
        }
        let project = serde_json::to_value(project).map_err(|e| e.to_string())?;
        parse_settings(project.clone(), &base.join("bench.cydervis"), false)?;
        Ok(Bus { project, databases })
    }

    pub(in crate::app) fn export_workspace(
        &self,
        ctx: &Context,
        path: &Path,
    ) -> Result<(), String> {
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("cyderworkspace"))
        {
            return Err("Choose a .cyderworkspace file.".into());
        }
        let base = path.parent().ok_or("Choose a workspace folder.")?;
        let mut remaining = WORKSPACE_LIMIT;
        let workspace = Workspace {
            version: 1,
            interfaces: self.interfaces.configuration(),
            focused: self.engine.slot.unwrap_or(1),
            primary: self.bundle_bus(ctx, base, None, &mut remaining)?,
            secondary: self
                .other
                .as_deref()
                .map(|other| self.bundle_bus(ctx, base, Some(other), &mut remaining))
                .transpose()?,
        };
        workspace.interfaces.validate()?;
        let bytes = serde_json::to_vec_pretty(&workspace).map_err(|e| e.to_string())?;
        if bytes.len() > WORKSPACE_LIMIT {
            return Err("Workspace exceeds 64 MiB.".into());
        }
        let mut temp = tempfile::NamedTempFile::new_in(base).map_err(|e| e.to_string())?;
        temp.write_all(&bytes)
            .and_then(|_| temp.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        temp.persist(path)
            .map_err(|e| format!("Could not export workspace. {e}"))?;
        Ok(())
    }

    fn unpack_bus(
        &self,
        bus: Bus,
        root: &Path,
        path: &Path,
    ) -> Result<(dual::Other, [f32; 2]), String> {
        let mut project = parse_settings(bus.project, path, false)?;
        let window = project.window;
        if usize::from(project.dbc.is_some()) + project.additional.len() != bus.databases.len() {
            return Err("Workspace database count does not match its references.".into());
        }
        // Only write beneath the application data folder. Content-addressed
        // copies keep Save project as references valid after a restart.
        let links = project.dbc.iter_mut().chain(&mut project.additional);
        for (link, encoded) in links.zip(bus.databases) {
            if link.path.contains(['/', '\\', ':']) || link.path.chars().any(char::is_control) {
                return Err("Invalid embedded DBC name.".into());
            }
            let data = STANDARD
                .decode(encoded)
                .map_err(|_| "Invalid embedded database data.")?;
            let text = crate::can_parser::decode_dbc(&data);
            let fingerprint = dbc_digest(&text);
            if fingerprint != link.sha256 {
                return Err(format!(
                    "{} does not match the workspace fingerprint.",
                    link.path
                ));
            }
            let key = sha256(&data);
            let directory = root.join(&key);
            fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
            let destination = directory.join(&link.path);
            if destination.try_exists().map_err(|e| e.to_string())? {
                let meta = fs::symlink_metadata(&destination).map_err(|e| e.to_string())?;
                if !meta.is_file()
                    || meta.len() != data.len() as u64
                    || limited_read(&destination, data.len())? != data
                {
                    return Err(format!(
                        "An edited database exists at {}. Move it before importing.",
                        destination.display()
                    ));
                }
            } else {
                let mut temp =
                    tempfile::NamedTempFile::new_in(&directory).map_err(|e| e.to_string())?;
                temp.write_all(&data).map_err(|e| e.to_string())?;
                temp.persist_noclobber(&destination)
                    .map_err(|e| e.to_string())?;
            }
            link.path = format!("{key}/{}", link.path);
        }
        let mut ready = self.prepare_project(project, root.join("workspace.cydervis"), None)?;
        if let Some(warning) = ready.project.warning.take() {
            return Err(warning);
        }
        ready.project.path = Some(path.to_owned());
        Ok((ready, window))
    }

    pub(in crate::app) fn load_workspace(
        &mut self,
        ctx: &Context,
        path: &Path,
        home: &Path,
    ) -> Result<(), String> {
        let busy = |engine: &Engine| {
            engine.connected().is_some() || engine.recording || engine.tx_stopping()
        };
        if self.joined.is_some()
            || self.picker.is_some()
            || busy(&self.engine)
            || self.other.as_ref().is_some_and(|o| busy(&o.engine))
        {
            return Err("Stop recording, finish filtering and disconnect both buses before loading a workspace.".into());
        }
        let file = limited_read(path, WORKSPACE_LIMIT)?;
        let data: Workspace =
            serde_json::from_slice(&file).map_err(|e| format!("Cannot read workspace. {e}"))?;
        if data.version != 1
            || !(1..=2).contains(&data.focused)
            || (data.secondary.is_none() && data.focused != 1)
        {
            return Err("Unsupported workspace version or invalid bus selection.".into());
        }
        data.interfaces.validate()?;
        let root = home.join("workspaces");
        let (ready, window) = self.unpack_bus(data.primary, &root, path)?;
        let peer = data
            .secondary
            .map(|bus| self.unpack_bus(bus, &root, path))
            .transpose()?;
        if let Some((other, _)) = &peer
            && (ready.engine.databases.draft.active != data.focused
                || other.engine.databases.draft.active != 3 - data.focused)
        {
            return Err("The workspace assigns a database to the wrong bus.".into());
        }
        // No part of the open workspace is replaced until both buses validate.
        self.install_project(ctx, ready, window);
        self.other = peer.map(|(mut other, _)| {
            self.engine.restore_pair(&mut other.engine, data.focused);
            Box::new(other)
        });
        self.interfaces.restore_configuration(data.interfaces);
        Ok(())
    }
}
