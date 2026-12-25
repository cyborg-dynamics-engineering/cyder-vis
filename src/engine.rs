//! The transport owns all timing and recording. The UI takes only the latest
//! sample per ID, a bounded matching trace and explicitly selected plot samples.
use crate::frame::CanFrame;
use crate::health::{Health, Metrics};
use crate::{
    can_io::{CanIo, Command, Event},
    can_parser::CanParser,
    dbc_filter::{DbcFilter, Selection},
    frequency,
    history::{self, History},
    incident::{self, Incidents},
    provenance::{Change, Event as Kind, Metadata, Source},
    recording::{
        Recorder,
        session::{Scope, Session},
    },
    timestamps::{Clock, Epoch, Timeline},
    timing::{Rule, Snapshot, Timing},
    trace_filter::TraceFilter,
};
#[cfg(windows)]
use crosscan::CanInterface;
pub mod headless;
mod pair;
#[cfg(test)]
thread_local! {
    // Per-thread mock for read-only UI and file-worker tests. Unrelated
    // transport tests may use real pipes concurrently.
    pub(crate) static MOCK_IO:std::cell::Cell<Option<(usize,usize)>>=const{std::cell::Cell::new(None)};
}
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    runtime::{Builder, Runtime},
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

#[derive(
    Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, serde::Serialize, serde::Deserialize,
)]
pub struct Id(pub u32, pub bool);

impl Id {
    pub fn of(f: &crosscan::can::CanFrame) -> Self {
        Self(f.id(), f.is_extended())
    }
    pub fn text(self, hex: bool) -> String {
        match (hex, self.1) {
            (true, true) => format!("0x{:08X}", self.0),
            (true, false) => format!("0x{:03X}", self.0),
            (false, true) => format!("0d{:09}", self.0),
            (false, false) => format!("0d{:04}", self.0),
        }
    }
}

pub struct Sample {
    pub frame: CanFrame,
    pub hz: f32,
}

#[derive(Default)]
struct Intervals {
    times: VecDeque<u128>,
    hz: f32,
}

#[derive(Default)]
struct Capture {
    fd: Option<crate::fd::Rates>,
    tap: Option<pair::Tap>,
    residual_us: Option<i128>,
    headless: bool,
    imu: Option<crate::imu::Inspector>,
    intervals: HashMap<Id, Intervals>,
    updates: HashMap<Id, Sample>,
    history: History,
    last_rx: Option<u64>,
    plotted: HashSet<Id>,
    pending: VecDeque<CanFrame>,
    received: u64,
    bits: usize,
    bitrate: u32,
    hardware: i32,
    trace_filter: TraceFilter,
    trace_expression: String,
    dbc_filter: DbcFilter,
    recorder: Option<Session>,
    failure: Option<String>,
    health: Health,
    timing: Timing,
    incidents: Incidents,
    incomplete: Option<String>,
}

impl Capture {
    fn advance(&mut self, now: u64) {
        if let Some(imu) = &mut self.imu {
            imu.advance(now);
        }
        self.trigger(now, None, false);
        self.timing.advance(now);
    }

    fn trigger(&mut self, now: u64, frame: Option<&CanFrame>, manual: bool) {
        if let Some(id) = self.incidents.heartbeat() {
            self.timing.check_one(id, now);
        }
        if let Err(e) = self
            .incidents
            .update(now, self.health, &self.timing.view, frame, manual)
        {
            self.failure = Some(e);
        }
    }

    fn start(&mut self, recorder: Recorder, scope: Scope, interface: &str) -> Result<(), String> {
        self.recorder = Some(Session::new(
            recorder,
            scope,
            interface,
            self.dbc_filter.selection(),
            &self.trace_expression,
            self.health,
        )?);
        self.incomplete = None;
        Ok(())
    }

    fn fail(&mut self, kind: &'static str, cause: String) {
        if let Some(session) = self.recorder.take() {
            let message = session.interrupt(kind, cause);
            self.failure = Some(message.clone());
            self.incomplete = Some(message);
        }
    }

    fn update_health(&mut self, metrics: Metrics) {
        if metrics == self.health.latest {
            return;
        }
        let lost = self.health.lost();
        self.health.update(metrics);
        if let Some(tap) = &mut self.tap
            && self.health.lost() > lost
        {
            tap.note(
                &format!("{} reported drops", self.health.lost() - lost),
                true,
            );
        }
        self.timing.coverage(self.health);
        if let Some(session) = self.recorder.as_mut() {
            match session.health(self.health) {
                Ok(Some(warning)) => self.incomplete = Some(warning),
                Ok(None) => {}
                Err(e) => self.fail("write_failure", e),
            }
        }
    }

    fn selection_changed(&mut self) {
        if let Some(active) = self.recorder.as_mut()
            && let Err(e) = active.selection(self.dbc_filter.selection(), &self.trace_expression)
        {
            self.fail("write_failure", e);
        }
    }

    #[cfg(test)]
    fn receive(&mut self, interface: &str, frame: CanFrame) {
        self.receive_at(interface, frame.timestamp().unwrap_or_default(), frame)
    }

    fn write_event(
        &mut self,
        interface: &str,
        start: Instant,
        value: impl Into<CanFrame>,
        event: Kind,
    ) {
        let now = start.elapsed().as_micros() as u64;
        let mut frame = value.into();
        frame.set_timestamp(Some(now));
        frame.meta = Metadata {
            event,
            source: Source::App,
            change: Change::Stable,
        };
        self.receive_at(interface, now, frame);
    }

    fn receive_at(&mut self, interface: &str, now: u64, mut frame: CanFrame) {
        if let Some(imu) = &mut self.imu {
            imu.observe(self.dbc_filter.parser(), &frame, now);
        }
        if let Some(tap) = &mut self.tap
            && let Err(e) = tap.record(interface, &frame)
        {
            self.failure = Some(e);
        }
        let rx = matches!(frame.meta.event, Kind::Unknown | Kind::Rx);
        if rx {
            self.residual_us = frame.timestamp().map(|t| i128::from(t) - i128::from(now));
            self.timing.receive(&frame, now);
        }
        self.trigger(now, Some(&frame), false);
        if !frame.meta.event.attempt() {
            self.bits += frame.nominal_bits();
        }
        if frame.is_error() {
            self.health.errors += 1;
        }
        let visible = self.dbc_filter.matches(&frame);
        if let Some(active) = self.recorder.as_mut()
            && let Err(e) = active.receive(&frame, interface, visible, &self.trace_filter)
        {
            self.fail("write_failure", e);
        }
        if self.headless || !visible {
            return;
        }
        if self.trace_filter.matches(&frame, interface) {
            self.history.push(interface, frame.clone());
            frame.trace_number = self.history.back().map(|e| e.number);
        }
        if !rx {
            return;
        }
        self.received += 1;
        self.last_rx = frame.timestamp();
        let id = Id::of(&frame);
        let interval = self.intervals.entry(id).or_default();
        let us = u128::from(frame.timestamp().unwrap_or_default());
        // Keep reordered frames in recordings, but do not regress a live row.
        if interval.times.back().is_some_and(|&last| us < last) {
            return;
        }
        interval.hz = frequency::update(&mut interval.times, interval.hz, us);
        if self.plotted.contains(&id) {
            // A frozen UI can miss plot samples. This limit never affects capture.
            if self.pending.len() == 65_536 {
                self.pending.pop_front();
            }
            self.pending.push_back(frame.clone());
        }
        self.updates.insert(
            id,
            Sample {
                frame,
                hz: interval.hz,
            },
        );
    }
}

struct Connection {
    task: JoinHandle<Result<(), String>>,
    commands: mpsc::UnboundedSender<Command>,
    stops: mpsc::UnboundedSender<oneshot::Sender<()>>,
    stopping: Option<oneshot::Receiver<()>>,
}

pub struct Engine {
    pub fd: Option<crate::fd::Rates>,
    pub tx_epoch: u64,
    pub slot: Option<u8>,
    pub peer_name: Option<String>,
    tx_target: Option<u64>,
    pub residual_us: Option<i128>,
    runtime: Runtime,
    start: Instant,
    last_meter: Instant,
    interface: String,
    connection: Option<Connection>,
    capture: Arc<Mutex<Capture>>,
    pub parser: CanParser,
    pub databases: crate::databases::Map,
    pending_map: Option<crate::databases::Map>,
    pub dbc_path: Option<PathBuf>,
    pub rows: Vec<Sample>,
    pub history: history::Rows,
    pub history_limit: usize,
    pub last_rx: Option<u64>,
    pub trace_filter: TraceFilter,
    pub plot_frames: VecDeque<CanFrame>,
    pub timeline: Timeline,
    pub received: u64,
    pub hardware: i32,
    pub bitrate: u32,
    pub load: Option<f64>,
    pub recording: bool,
    pub recording_scope: Scope,
    pub health: Health,
    pub timing: Snapshot,
    pub incident: incident::State,
    pub incomplete: Option<String>,
    pub display_paused: bool,
    pub errors: VecDeque<String>,
    pub generation: u64,
    pub dbc_generation: u64,
}

impl Engine {
    pub fn new() -> std::io::Result<Self> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let start = Instant::now();
        let epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Ok(Self {
            fd: None,
            tx_epoch: 0,
            slot: None,
            peer_name: None,
            tx_target: None,
            residual_us: None,
            runtime,
            start,
            last_meter: start,
            interface: String::new(),
            connection: None,
            capture: Arc::default(),
            parser: CanParser::new(),
            databases: crate::databases::Map {
                draft: crate::databases::Draft::single(None),
                ..Default::default()
            },
            pending_map: None,
            dbc_path: None,
            rows: Vec::new(),
            history: VecDeque::new(),
            history_limit: history::DEFAULT_LIMIT,
            last_rx: None,
            trace_filter: TraceFilter::default(),
            plot_frames: VecDeque::new(),
            timeline: Timeline::new(epoch.min(u64::MAX as u128) as u64),
            received: 0,
            hardware: 0,
            bitrate: 0,
            load: None,
            recording: false,
            recording_scope: Scope::default(),
            health: Health::default(),
            timing: Snapshot::default(),
            incident: incident::State::default(),
            incomplete: None,
            display_paused: false,
            errors: VecDeque::new(),
            generation: 0,
            dbc_generation: 0,
        })
    }
    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }
    pub fn replace_offline(&mut self, mut ready: Self) {
        debug_assert!(self.connection.is_none() && ready.connection.is_none());
        // Interface discovery belongs to the desktop runtime, not the project.
        std::mem::swap(&mut self.runtime, &mut ready.runtime);
        ready.start = self.start;
        let epoch = ready.timeline.epoch;
        ready.timeline = self.timeline;
        ready.timeline.epoch = epoch;
        ready.timeline.start_recording(0);
        *self = ready;
    }
    pub fn error(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        if !msg.is_empty() && !self.errors.contains(&msg) {
            self.errors.push_back(msg);
        }
    }
    pub fn connected(&self) -> Option<&str> {
        self.connection.as_ref().map(|_| self.interface.as_str())
    }
    pub fn interface(&self) -> &str {
        &self.interface
    }

    pub fn enable_imu(&mut self) {
        self.capture.lock().unwrap().imu =
            crate::imu::Inspector::compatible(&self.parser).then(Default::default);
    }
    pub fn inspection(&self) -> Option<crate::imu::View> {
        self.capture
            .lock()
            .unwrap()
            .imu
            .as_ref()
            .map(|i| i.view.clone())
    }
    pub fn request_imu(
        &self,
        request: crate::imu::Read,
        armed_generation: u64,
    ) -> Result<(), String> {
        let c = self
            .connection
            .as_ref()
            .ok_or("Connect the IMU interface first.")?;
        if self.generation != armed_generation
            || !self.tx_enabled()
            || !crate::imu::Inspector::compatible(&self.parser)
        {
            return Err(
                "Target, database or TX state changed. Check the profile and arm again.".into(),
            );
        }
        let mut state = self.capture.lock().unwrap();
        let inspector = state
            .imu
            .as_mut()
            .ok_or("Open the verified IMU project first.")?;
        let frame = inspector.start(request, self.start.elapsed().as_micros() as u64)?;
        if c.commands.send(Command::Send(frame)).is_err() {
            inspector.cancel("Connection closed");
            return Err("Connection closed.".into());
        }
        Ok(())
    }

    pub fn connect(&mut self, name: &str) -> Result<(), String> {
        #[cfg(test)]
        if let Some((open, write)) = MOCK_IO.get() {
            MOCK_IO.set(Some((open + 1, write)));
            return Err("Unexpected test connection".into());
        }
        if self.connection.is_some() {
            return Err("Disconnect the current interface first.".into());
        }
        if Some(name) == self.peer_name.as_deref() {
            return Err("This adapter is in use by the other bus.".into());
        }
        if self
            .capture
            .lock()
            .unwrap()
            .tap
            .as_ref()
            .is_some_and(|tap| tap.name != name)
        {
            return Err("Stop the two-bus recording before replacing an adapter.".into());
        }
        if name.is_empty() {
            return Err("Choose an interface.".into());
        }
        let warning = crate::system_tools::can_utils_warning();
        if !warning.is_empty() {
            return Err(warning);
        }
        if name != self.interface {
            self.reset_display();
            self.interface = name.to_owned();
        }
        let (commands, receiver) = mpsc::unbounded_channel();
        self.health = Health::default();
        self.tx_target = None;
        {
            let mut state = self.capture.lock().unwrap();
            state.health = self.health;
            state.residual_us = None;
        }
        let (stops, control) = mpsc::unbounded_channel();
        self.last_meter = Instant::now();
        let task = self.runtime.spawn(run_bus(
            name.to_owned(),
            self.start,
            self.capture.clone(),
            receiver,
            control,
        ));
        self.connection = Some(Connection {
            task,
            commands,
            stops,
            stopping: None,
        });
        self.generation += 1;
        if let Some(i) = &mut self.capture.lock().unwrap().imu {
            *i = Default::default();
        }
        Ok(())
    }

    pub fn disconnect(&mut self) {
        self.tx_target = None;
        self.pending_map = None;
        if let Some(mut connection) = self.connection.take() {
            // Closing the priority channel bypasses any queued sends.
            drop(connection.stops);
            if let Some(imu) = &mut self.capture.lock().unwrap().imu {
                imu.cancel("Disconnected");
            }
            let result = self.runtime.block_on(async {
                match tokio::time::timeout(Duration::from_secs(2), &mut connection.task).await {
                    Ok(r) => r.map_err(|e| e.to_string())?,
                    Err(_) => {
                        connection.task.abort();
                        let _ = connection.task.await;
                        Err("CAN transport did not close within two seconds.".into())
                    }
                }
            });
            if let Err(e) = result {
                self.capture
                    .lock()
                    .unwrap()
                    .fail("premature_end", e.clone());
                self.error(e);
            }
            self.disarm();
            if let Err(e) = self.stop_recording() {
                self.error(e);
            }
            self.display_paused = false;
            self.capture.lock().unwrap().timing.disconnect();
            self.collect();
            self.hardware = 0;
            self.bitrate = 0;
            self.fd = None;
            self.load = None;
            let mut state = self.capture.lock().unwrap();
            if let Some(tap) = &mut state.tap {
                tap.note("disconnected", true);
            }
            state.residual_us = None;
            self.residual_us = None;
            state.bits = 0;
            state.bitrate = 0;
            state.fd = None;
            state.hardware = 0;
            state.intervals.clear();
        }
    }
    pub fn tick(&mut self) {
        if let Some(c) = &mut self.connection {
            if c.task.is_finished() {
                self.disconnect();
            } else {
                if let Some(ack) = &mut c.stopping
                    && ack.try_recv().is_ok()
                {
                    c.stopping = None;
                    if let Some(map) = self.pending_map.take()
                        && let Err(e) = self.commit_map(map)
                    {
                        self.error(e);
                    }
                }
                self.collect();
            }
        }
    }
    pub fn stop_all_tx(&mut self) {
        self.tx_epoch = self.tx_epoch.wrapping_add(1);
        self.tx_target = None;
        if let Some(c) = &mut self.connection
            && c.stopping.is_none()
        {
            let (ack, stopped) = oneshot::channel();
            // A closed control channel means the bus task is exiting. Stay
            // locked until tick observes its result and disconnects.
            c.stopping = Some(stopped);
            let _ = c.stops.send(ack);
            if let Some(i) = &mut self.capture.lock().unwrap().imu {
                i.cancel("Stopped");
            }
        }
    }
    pub fn tx_stopping(&self) -> bool {
        self.connection
            .as_ref()
            .is_some_and(|c| c.stopping.is_some())
    }
    pub fn send_fd(&self, token: (u64, u64), frame: CanFrame) -> Result<(), String> {
        if token != (self.generation, self.tx_epoch) || !self.tx_enabled() {
            return Err("TX target changed. Arm the frame again.".into());
        }
        let rates = self.fd.ok_or("This adapter is classic-only.")?;
        rates.validate(self.fd, &frame)?;
        self.enqueue(Command::SendFd(frame))
    }
    pub fn send(&self, cmd: Command) -> Result<(), String> {
        if matches!(cmd, Command::SendFd(_)) {
            return Err("Use the explicit CAN FD arm control.".into());
        }
        self.enqueue(cmd)
    }
    fn enqueue(&self, cmd: Command) -> Result<(), String> {
        #[cfg(test)]
        if let Some((open, write)) = MOCK_IO.get() {
            MOCK_IO.set(Some((open, write + 1)));
            return Err("Unexpected test send".into());
        }
        if self.tx_stopping() {
            return Err("Wait for Stop All TX to finish.".into());
        }
        if self.slot.is_some() && !self.tx_enabled() && !matches!(cmd, Command::Cancel(_)) {
            return Err("Choose this bus as the TX target first.".into());
        }
        if !matches!(cmd, Command::Cancel(_))
            && self
                .capture
                .lock()
                .unwrap()
                .imu
                .as_ref()
                .is_some_and(|i| i.view.busy)
        {
            return Err("Wait for the IMU read to finish.".into());
        }
        self.connection
            .as_ref()
            .ok_or("Connect to a CAN interface first.")?
            .commands
            .send(cmd)
            .map_err(|_| "The CAN connection closed.".into())
    }
    fn collect(&mut self) {
        let Ok(mut state) = self.capture.try_lock() else {
            return;
        };
        self.residual_us = state.residual_us;
        self.hardware = state.hardware;
        self.bitrate = state.bitrate;
        self.fd = state.fd;
        self.recording = state.recorder.is_some();
        self.health = state.health;
        state.advance(self.start.elapsed().as_micros() as u64);
        self.incident.clone_from(&state.incidents.state);
        self.timing.clone_from(&state.timing.view);
        self.incomplete.clone_from(&state.incomplete);
        if let Some(e) = state.failure.take() {
            self.errors.push_back(e);
        }
        let elapsed = self.last_meter.elapsed();
        if elapsed >= Duration::from_millis(500) {
            let bits = std::mem::take(&mut state.bits);
            self.load = (state.bitrate > 0)
                .then(|| bits as f64 * 100.0 / elapsed.as_secs_f64() / state.bitrate as f64);
            self.last_meter = Instant::now();
        }
        // The receiver keeps recording and updating bounded display buffers.
        // On resume, show the latest samples without replaying a UI backlog.
        if self.display_paused {
            return;
        }
        if state.received != self.received {
            self.received = state.received;
            self.last_rx = state.last_rx;
        }
        state.history.sync(&mut self.history);
        let updates = std::mem::take(&mut state.updates);
        self.plot_frames.append(&mut state.pending);
        drop(state);
        for (id, sample) in updates {
            match self.rows.binary_search_by_key(&id, |s| Id::of(&s.frame)) {
                Ok(index) => self.rows[index] = sample,
                Err(index) => self.rows.insert(index, sample),
            }
        }
    }
    pub fn clear(&mut self, id: Option<Id>) {
        let mut state = self.capture.lock().unwrap();
        if let Some(id) = id {
            state.intervals.remove(&id);
            state.updates.remove(&id);
            self.rows.retain(|s| Id::of(&s.frame) != id);
        } else {
            state.intervals.clear();
            state.updates.clear();
            self.rows.clear();
        }
    }
    fn reset_display(&mut self) {
        self.clear(None);
        let mut state = self.capture.lock().unwrap();
        state.history.clear();
        state.last_rx = None;
        self.last_rx = None;
        state.pending.clear();
        state.received = 0;
        self.history.clear();
        self.received = 0;
        self.plot_frames.clear();
    }
    pub fn set_plotted(&mut self, ids: HashSet<Id>) {
        self.capture.lock().unwrap().plotted = ids;
    }
    pub fn expectations(&self) -> Vec<(Id, Option<Rule>)> {
        let state = self.capture.lock().unwrap();
        let timing = &state.timing;
        timing
            .overrides
            .get(&self.interface)
            .unwrap_or(&timing.project)
            .iter()
            .map(|(&id, &rule)| (id, rule))
            .collect()
    }
    pub fn load_expectations(&mut self, items: Vec<(Id, Option<Rule>)>) -> Result<(), String> {
        let mut rules = std::collections::BTreeMap::new();
        for (id, rule) in items {
            if id.0 > if id.1 { 0x1fff_ffff } else { 0x7ff }
                || rules
                    .insert(id, rule.map(Rule::validate).transpose()?)
                    .is_some()
            {
                return Err("Invalid or duplicate heartbeat ID in project.".into());
            }
        }
        self.capture.lock().unwrap().timing.project = rules;
        Ok(())
    }
    pub fn set_timing(&mut self, id: Id, rule: Option<Option<Rule>>) -> Result<(), String> {
        let mut state = self.capture.lock().unwrap();
        if state.incidents.heartbeat() == Some(id) {
            return Err("Disarm triggered recording before changing this heartbeat.".into());
        }
        state
            .timing
            .configure(id, rule, self.start.elapsed().as_micros() as u64)
    }
    pub fn single_map(&self, path: Option<PathBuf>) -> crate::databases::Draft {
        let mut d = crate::databases::Draft::single(path);
        if let Some(n) = self.slot {
            d.active = n;
            for (bus, _) in &mut d.files {
                *bus = n;
            }
        }
        d
    }
    pub fn load_dbc(&mut self, path: Option<PathBuf>) -> Result<(), String> {
        self.apply_map(self.single_map(path).stage()?.finish()?)
    }
    pub fn apply_map(&mut self, map: crate::databases::Map) -> Result<(), String> {
        if self.slot.is_some_and(|n| n != map.draft.active) {
            return Err("Apply the database to the focused bus.".into());
        }
        if self.pending_map.is_some() {
            return Err("A database update is waiting for TX to stop.".into());
        }
        if self.databases.draft == map.draft
            && self
                .databases
                .files
                .iter()
                .zip(&map.files)
                .all(|(a, b)| a.digest == b.digest)
        {
            return Ok(());
        }
        if self.capture.lock().unwrap().incidents.state.armed {
            return Err("Finish the trigger window and disarm incident capture before applying a new DBC. Continuous recording can stay on.".into());
        }
        if self.connected().is_some() {
            self.stop_all_tx();
            self.pending_map = Some(map);
            return Ok(());
        }
        self.commit_map(map)
    }
    fn commit_map(&mut self, map: crate::databases::Map) -> Result<(), String> {
        let parser = map.parser();
        let path = map.path();
        let mut next = DbcFilter::default();
        next.update_parser(&parser);
        let mut state = self.capture.lock().unwrap();
        if state.incidents.state.armed {
            return Err("Disarm triggered capture before applying a DBC.".into());
        }
        // The same mutex serializes RX, selection changes, raw writes, and
        // the sidecar counter. Stage parsing and stop TX outside this lock.
        if let Some(dbc) = parser.dbc() {
            let mut selection = state.dbc_filter.selection().clone();
            if let Some(names) = selection.messages.as_mut() {
                names.retain(|name| dbc.messages.iter().any(|m| &m.name == name));
            }
            next.set_selection(selection)?;
        }
        if let Some(active) = state.recorder.as_mut() {
            active.database(&parser)?;
        }
        state.dbc_filter = next;
        state.imu = None;
        state.selection_changed();
        state.plotted.clear();
        state.pending.clear();
        state.updates.clear();
        if self.connection.is_some() {
            state.timing.connect(
                &self.interface,
                &parser,
                self.start.elapsed().as_micros() as u64,
            );
        }
        self.plot_frames.clear();
        self.rows.clear();
        self.dbc_generation += 1;
        self.parser = parser;
        self.dbc_path = path;
        self.databases = map;
        Ok(())
    }
    pub fn selection(&self) -> Selection {
        self.capture.lock().unwrap().dbc_filter.selection().clone()
    }
    pub fn select_messages(&mut self, selection: Selection) -> Result<(), String> {
        let mut state = self.capture.lock().unwrap();
        state.dbc_filter.set_selection(selection)?;
        state.selection_changed();
        let Capture {
            updates,
            dbc_filter,
            history,
            ..
        } = &mut *state;
        updates.retain(|_, sample| dbc_filter.matches(&sample.frame));
        self.rows.retain(|s| dbc_filter.matches(&s.frame));
        history.retain(|f| dbc_filter.matches(f));
        self.history.retain(|f| dbc_filter.matches(f));
        if !self.display_paused {
            history.sync(&mut self.history);
        }
        state.pending.clear();
        self.plot_frames.clear();
        Ok(())
    }
    pub fn resize_history(&mut self, limit: usize) {
        self.history_limit = limit.clamp(1, history::MAX_LIMIT);
        self.capture
            .lock()
            .unwrap()
            .history
            .trim(self.history_limit);
        self.history
            .drain(..self.history.len().saturating_sub(self.history_limit));
    }
    pub fn filter_trace(&mut self, text: &str) -> Result<(), String> {
        let filter = TraceFilter::parse(text)?;
        let mut state = self.capture.lock().unwrap();
        state.trace_filter = filter.clone();
        state.history.retain(|e| filter.matches(e, &e.bus));
        self.history.retain(|e| filter.matches(e, &e.bus));
        state.trace_expression = text.to_owned();
        state.selection_changed();
        self.trace_filter = filter;
        Ok(())
    }
    pub fn set_epoch(&mut self, epoch: Epoch) {
        if !self.recording && !self.incident.armed {
            self.timeline.epoch = epoch;
        }
    }
    pub fn arm(&mut self, config: incident::Config, directory: PathBuf) -> Result<(), String> {
        let mut state = self.capture.lock().unwrap();
        if !state.timing.view.connected {
            return Err("Connect before arming.".into());
        }
        let now = self.start.elapsed().as_micros() as u64;
        let mut timeline = self.timeline;
        timeline.start_recording(now);
        let Capture {
            incidents,
            health,
            timing,
            ..
        } = &mut *state;
        timing.advance(now);
        incidents.arm(
            incident::Arm {
                config,
                directory,
                interface: self.interface.clone(),
                origin: timeline.origin(),
                parser: self.parser.clone(),
            },
            now,
            *health,
            &timing.view,
        )?;
        self.incident.clone_from(&incidents.state);
        Ok(())
    }
    pub fn mark(&mut self) {
        let mut state = self.capture.lock().unwrap();
        state.trigger(self.start.elapsed().as_micros() as u64, None, true);
        self.incident.clone_from(&state.incidents.state);
    }
    pub fn disarm(&mut self) {
        let mut state = self.capture.lock().unwrap();
        let now = self.start.elapsed().as_micros() as u64;
        if let Err(e) = state.incidents.stop(now) {
            self.errors.push_back(e);
        }
        self.incident.clone_from(&state.incidents.state);
    }
    pub fn start_recording(
        &mut self,
        path: &Path,
        mode: i32,
        format: &str,
    ) -> Result<Vec<PathBuf>, String> {
        if self.connected().is_none() {
            return Err("Connect before recording.".into());
        }
        if self.recording {
            return Err("Already recording.".into());
        }
        let mut timeline = self.timeline;
        timeline.start_recording(self.start.elapsed().as_micros() as u64);
        let recorder = Recorder::start(path, mode, format, self.parser.clone(), timeline.origin())?;
        let paths = recorder.paths.clone();
        self.capture
            .lock()
            .unwrap()
            .start(recorder, self.recording_scope, &self.interface)?;
        self.timeline = timeline;
        self.incomplete = None;
        self.recording = true;
        Ok(paths)
    }
    pub fn stop_recording(&mut self) -> Result<(), String> {
        self.recording = false;
        let mut state = self.capture.lock().unwrap();
        if let Some(recorder) = state.recorder.take()
            && let Err(error) = recorder.finish(state.health)
        {
            state.incomplete = Some(error.clone());
            self.incomplete = Some(error.clone());
            return Err(error);
        }
        Ok(())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.disconnect();
    }
}

async fn run_bus(
    interface: String,
    start: Instant,
    capture: Arc<Mutex<Capture>>,
    commands: mpsc::UnboundedReceiver<Command>,
    stops: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
) -> Result<(), String> {
    #[cfg(windows)]
    use crate::service_can::ServiceCan as Socket;
    #[cfg(target_os = "linux")]
    use crate::socket_can::LinuxCan as Socket;

    let mut socket = Socket::open(&interface)
        .await
        .map_err(|e| format!("Cannot open {interface}: {e}"))?;
    let bitrate = socket
        .get_bitrate()
        .await
        .map_err(|e| format!("Cannot read {interface} bitrate: {e}"))?
        .unwrap_or_default();
    {
        let mut state = capture.lock().unwrap();
        if let Some(tap) = &mut state.tap {
            tap.reconnect();
        }
        state.bitrate = bitrate;
        #[cfg(target_os = "linux")]
        {
            state.fd = socket.fd.filter(|_| socket.fd_tx);
        }
        let parser = state.dbc_filter.parser().clone();
        state
            .timing
            .connect(&interface, &parser, start.elapsed().as_micros() as u64);
        state.update_health(socket.metrics_snapshot());
        #[cfg(windows)]
        {
            state.hardware = socket.hardware_timestamp_status();
        }
    }
    let mut io = CanIo::new(commands, stops);
    let submitted = capture.clone();
    let name = interface.clone();
    io.before_write = Some(Box::new(move |frame| {
        submitted
            .lock()
            .unwrap()
            .write_event(&name, start, frame, Kind::Submitted);
    }));
    let mut clock = Clock::default();
    loop {
        let event = io.next(&mut socket).await;
        let mut state = capture.lock().unwrap();
        state.update_health(socket.metrics_snapshot());
        match event {
            Event::Closed => return Ok(()),
            Event::Sent(frame) => state.write_event(&interface, start, frame, Kind::Accepted),
            Event::WriteError(frame, e) => {
                state.write_event(&interface, start, frame, Kind::Failed);
                return Err(format!("Transmit on {interface} failed: {e}"));
            }
            Event::Maintenance => {
                state.advance(start.elapsed().as_micros() as u64);
                if let Some(r) = state.recorder.as_mut()
                    && let Err(e) = r.flush_if_due()
                {
                    state.fail("write_failure", e);
                }
            }
            Event::Received(result) => {
                let mut frame =
                    result.map_err(|e| format!("Receive on {interface} failed: {e}"))?;
                #[cfg(windows)]
                {
                    state.hardware = socket.hardware_timestamp_status();
                }
                let now = start.elapsed().as_micros() as u64;
                clock.application(&mut frame, now);
                state.receive_at(&interface, now, frame);
            }
        }
    }
}

#[cfg(all(windows, test))]
mod service_tests;

#[cfg(test)]
mod tests;
