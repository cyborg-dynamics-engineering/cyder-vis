//! Disk access, decoding and CSV conversion run on a private worker. Opening a
//! new file, changing the DBC and filtering only replace the index on success.
use super::super::{
    compare,
    offline::{ExportSize, FilterSpec, Selection},
    reader::{Capture, CaptureInfo, Page},
};
use crate::can_parser::CanParser;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
};

pub(super) enum Command {
    Compare(PathBuf, compare::Options),
    Evidence(PathBuf, Arc<compare::Report>),
    Probe(super::super::replay::Position),
    Map(CanParser, String),
    Replay,
    Slice(PathBuf, (i64, i64)),
    Open(PathBuf),
    Dbc(Option<PathBuf>),
    Filter(FilterSpec),
    Estimate(bool, Option<(i64, i64)>),
    Export(PathBuf),
    Page {
        group: usize,
        offset: u64,
        limit: usize,
    },
}

impl Command {
    pub fn status(&self) -> &'static str {
        match self {
            Self::Compare(..) => "Comparing complete captures…",
            Self::Evidence(..) => "Writing marked excerpt…",
            Self::Probe(_) => "Reading matching payloads…",
            Self::Replay => "Building read-only timeline…",
            Self::Slice(..) => "Saving selected time range…",
            Self::Open(_) => "Opening capture…",
            Self::Dbc(_) | Self::Map(..) => "Updating DBC…",
            Self::Filter(_) => "Filtering capture…",
            Self::Estimate(..) => "Estimating CSV size…",
            Self::Export(_) => "Converting to CSV… Close the viewer to cancel.",
            Self::Page { .. } => "Reading capture…",
        }
    }
}

#[derive(Default)]
pub(super) struct Index {
    pub incident: Option<crate::incident::Info>,
    pub path: Option<PathBuf>,
    pub dbc: Option<PathBuf>,
    pub filter: FilterSpec,
    pub info: Option<CaptureInfo>,
    pub messages: BTreeMap<String, u64>,
    pub non_decoded: u64,
}

pub(super) enum Reply {
    Comparison(Arc<compare::Report>),
    Probe(crate::probe::Input),
    Replay(super::super::replay::Replay),
    Slice(PathBuf),
    Indexed { index: Box<Index>, new_file: bool },
    Page(Page),
    Estimated(ExportSize),
    Exported(PathBuf, ExportSize),
}

pub(super) struct Worker {
    pub commands: SyncSender<Command>,
    pub replies: Receiver<Result<Reply, String>>,
    cancelled: Arc<AtomicBool>,
}

impl Worker {
    pub fn new() -> Self {
        let (commands, input) = mpsc::sync_channel(1);
        let (output, replies) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancellation = Arc::clone(&cancelled);
        std::thread::spawn(move || {
            #[cfg(test)]
            crate::engine::MOCK_IO.set(Some((0, 0)));
            let mut session = Session {
                capture: None,
                source: None,
                dbc: None,
                parser: CanParser::new(),
                selected: Selection::default(),
            };
            while let Ok(command) = input.recv() {
                if cancellation.load(Ordering::Relaxed) {
                    break;
                }
                let result = session.execute(command, &cancellation);
                #[cfg(test)]
                assert_eq!(crate::engine::MOCK_IO.get(), Some((0, 0)));
                if output.send(result).is_err() {
                    break;
                }
            }
        });
        Self {
            commands,
            replies,
            cancelled,
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

struct Session {
    capture: Option<Capture>,
    source: Option<PathBuf>,
    dbc: Option<PathBuf>,
    parser: CanParser,
    selected: Selection,
}

impl Session {
    fn execute(&mut self, command: Command, cancelled: &AtomicBool) -> Result<Reply, String> {
        let mut filter = FilterSpec::default();
        let new_file = matches!(command, Command::Open(_));
        let no_file = "Open an MF4 or candump file first.";
        match command {
            Command::Compare(reference, options) => {
                let result = compare::compare(
                    &reference,
                    self.source.as_deref().ok_or(no_file)?,
                    options,
                    &self.parser,
                    cancelled,
                )?;
                return Ok(Reply::Comparison(Arc::new(result)));
            }
            Command::Evidence(path, report) => {
                compare::excerpt(
                    self.source.as_deref().ok_or(no_file)?,
                    &path,
                    &report,
                    cancelled,
                )?;
                return Ok(Reply::Slice(path));
            }
            Command::Probe(pos) => {
                return self
                    .selected
                    .probe(
                        self.capture.as_mut().ok_or(no_file)?,
                        &self.parser,
                        cancelled,
                        pos,
                    )
                    .map(Reply::Probe);
            }
            Command::Replay => {
                let info = self.source.as_deref().and_then(crate::incident::Info::read);
                let replay = self.selected.replay(
                    self.capture.as_mut().ok_or(no_file)?,
                    &self.parser,
                    info.as_ref(),
                    cancelled,
                )?;
                return Ok(Reply::Replay(replay));
            }
            Command::Slice(path, range) => {
                self.selected.slice(
                    self.capture.as_mut().ok_or(no_file)?,
                    &self.parser,
                    self.source.as_deref().ok_or(no_file)?,
                    &path,
                    range,
                    cancelled,
                )?;
                return Ok(Reply::Slice(path));
            }
            Command::Open(path) => {
                let mut candidate = Capture::open(&path, cancelled)?;
                self.selected = Selection::build(&mut candidate, &self.parser, &filter, cancelled)?;
                self.capture = Some(candidate);
                self.source = Some(path);
            }
            Command::Map(parser, label) => {
                if let Some(capture) = &mut self.capture {
                    self.selected = Selection::build(capture, &parser, &filter, cancelled)?;
                }
                self.dbc = Some(label.into());
                self.parser = parser;
            }
            Command::Dbc(path) => {
                let mut parser = CanParser::new();
                if let Some(path) = &path {
                    parser
                        .open_dbc(path.to_str().ok_or("Invalid DBC path.")?.to_owned())
                        .map_err(|e| format!("Cannot load DBC: {e}"))?;
                }
                if let Some(capture) = &mut self.capture {
                    self.selected = Selection::build(capture, &parser, &filter, cancelled)?;
                }
                self.dbc = path;
                self.parser = parser;
            }
            Command::Filter(spec) => {
                let capture = self.capture.as_mut().ok_or(no_file)?;
                self.selected = Selection::build(capture, &self.parser, &spec, cancelled)?;
                filter = spec;
            }
            Command::Estimate(structured, range) => {
                self.selected.range = range;
                self.selected.structured = structured;
                let capture = self.capture.as_mut().ok_or(no_file)?;
                let size = self.selected.estimate(capture, &self.parser, cancelled)?;
                return Ok(Reply::Estimated(size));
            }
            Command::Export(path) => {
                let capture = self.capture.as_mut().ok_or(no_file)?;
                let source = self.source.as_ref().ok_or(no_file)?;
                let size = self
                    .selected
                    .export(capture, &self.parser, source, &path, cancelled)?;
                return Ok(Reply::Exported(path, size));
            }
            Command::Page {
                group,
                offset,
                limit,
            } => {
                let capture = self.capture.as_mut().ok_or(no_file)?;
                let page =
                    self.selected
                        .page(capture, group, offset, limit, &self.parser, cancelled)?;
                return Ok(Reply::Page(page));
            }
        }
        Ok(Reply::Indexed {
            index: Box::new(Index {
                incident: self.source.as_deref().and_then(crate::incident::Info::read),
                path: self.source.clone(),
                dbc: self.dbc.clone(),
                filter,
                info: self
                    .capture
                    .as_ref()
                    .map(|capture| self.selected.info(capture)),
                messages: std::mem::take(&mut self.selected.messages),
                non_decoded: self.selected.non_decoded,
            }),
            new_file,
        })
    }
}
