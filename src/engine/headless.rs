//! Receive-only recording. This path never constructs a desktop, TX row,
//! command sender or scheduler. Live and virtual input share Capture.
mod storage;
#[cfg(test)]
mod tests;
use super::*;
use crate::app::{RecordingProfile, recording_profile};
#[cfg(target_os = "macos")]
use crate::mac_can::MacBus as CaptureSocket;
#[cfg(target_os = "linux")]
use crate::socket_can::LinuxCan as CaptureSocket;
use std::{
    ffi::OsString,
    sync::atomic::{AtomicBool, Ordering},
};
use storage::Storage;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
static STOP: AtomicBool = AtomicBool::new(false);

struct Options {
    interface: String,
    project: PathBuf,
    out: PathBuf,
    simulate: Option<PathBuf>,
    realtime: bool,
    triggers: bool,
    quota: u64,
    frames: u64,
    seconds: u64,
    duration: Option<u64>,
    check: bool,
}

pub const RECORD_USAGE: &str = "Usage: cydervis record --interface can0 --project bench.cydervis [--output DIR] [--triggers] [--rotate-frames N] [--rotate-seconds N] [--quota-bytes N] [--duration-seconds N] [--check] [--simulate FILE.log [--realtime]]\n--output is required unless checking a project with --check.";

impl Options {
    fn parse(args: Vec<OsString>) -> Result<Self> {
        let usage = RECORD_USAGE;
        let mut o = Self {
            interface: String::new(),
            project: PathBuf::new(),
            out: PathBuf::new(),
            simulate: None,
            realtime: false,
            triggers: false,
            quota: 4_000_000_000,
            frames: 100_000,
            seconds: 60,
            duration: None,
            check: false,
        };
        let mut args = args.into_iter();
        while let Some(flag) = args.next() {
            let mut next = || args.next().ok_or(usage);
            match flag.to_str().ok_or(usage)? {
                "--interface" => o.interface = next()?.into_string().map_err(|_| usage)?,
                "--project" => o.project = next()?.into(),
                "--output" => o.out = next()?.into(),
                "--simulate" => o.simulate = Some(next()?.into()),
                "--realtime" => o.realtime = true,
                "--triggers" => o.triggers = true,
                "--check" => o.check = true,
                "--quota-bytes" => o.quota = next()?.to_str().ok_or(usage)?.parse()?,
                "--rotate-frames" => o.frames = next()?.to_str().ok_or(usage)?.parse()?,
                "--rotate-seconds" => o.seconds = next()?.to_str().ok_or(usage)?.parse()?,
                "--duration-seconds" => o.duration = Some(next()?.to_str().ok_or(usage)?.parse()?),
                _ => return Err(usage.into()),
            }
        }
        #[cfg(target_os = "macos")]
        if o.simulate.is_none() && !crate::mac_can::valid_channel(&o.interface) {
            return Err(
                "Use a canserver channel of 1–40 ASCII letters, digits, underscores or hyphens."
                    .into(),
            );
        }
        let max_length = if cfg!(target_os = "macos") { 40 } else { 15 };
        if o.interface.is_empty()
            || o.interface.len() > max_length
            || o.interface == "any"
            || o.project.as_os_str().is_empty()
            || (!o.check && o.out.as_os_str().is_empty())
            || o.quota == 0
            || o.frames == 0
            || o.seconds == 0
            || o.duration == Some(0)
            || o.realtime && o.simulate.is_none()
        {
            return Err(usage.into());
        }
        Ok(o)
    }
}

struct Run {
    options: Options,
    config: RecordingProfile,
    capture: Capture,
    timeline: Timeline,
    storage: Storage,
    current: Option<PathBuf>,
    from: u64,
    count: u64,
    now: u64,
    last_check: u64,
}

fn configure(o: &Options, p: &RecordingProfile) -> Result<Capture> {
    let mut c = Capture {
        headless: true,
        trace_expression: p.trace.clone(),
        trace_filter: TraceFilter::parse(&p.trace)?,
        ..Default::default()
    };
    c.dbc_filter.update_parser(&p.parser);
    if p.parser.dbc().is_some() {
        c.dbc_filter.set_selection(p.selection.clone())?;
    }
    for &(id, rule) in &p.expectations {
        if id.0 > if id.1 { 0x1fff_ffff } else { 0x7ff }
            || c.timing
                .project
                .insert(id, rule.map(Rule::validate).transpose()?)
                .is_some()
        {
            return Err("Invalid or duplicate heartbeat ID.".into());
        }
    }
    c.timing.connect(&o.interface, &p.parser, 0);
    if o.triggers {
        p.triggers.validate(&p.parser, &c.timing.view)?;
    }
    Ok(c)
}

impl Run {
    fn start(o: Options, p: RecordingProfile, mut capture: Capture, epoch: u64) -> Result<Self> {
        let storage = Storage::open(&o.out, o.quota)?;
        let mut timeline = Timeline::new(epoch);
        timeline.epoch = p.epoch;
        if o.triggers {
            capture.incidents.arm(
                incident::Arm {
                    config: p.triggers.clone(),
                    directory: storage.incidents.clone(),
                    interface: o.interface.clone(),
                    origin: timeline.origin(),
                    parser: p.parser.clone(),
                },
                0,
                capture.health,
                &capture.timing.view,
            )?;
            capture.incidents.protect();
        }
        let mut run = Self {
            options: o,
            config: p,
            capture,
            timeline,
            storage,
            current: None,
            from: 0,
            count: 0,
            now: 0,
            last_check: 0,
        };
        run.begin()?;
        Ok(run)
    }

    fn begin(&mut self) -> Result<()> {
        self.from = self.now;
        self.count = 0;
        self.timeline.start_recording(self.from);
        let folder = self.storage.begin()?;
        let recorder = Recorder::start(
            &folder,
            self.config.mode,
            self.config.format,
            self.config.parser.clone(),
            self.timeline.origin(),
        )?;
        self.capture
            .start(recorder, self.config.scope, &self.options.interface)?;
        eprintln!("Recording {}", folder.display());
        self.current = Some(folder);
        Ok(())
    }

    fn finalize(&mut self) -> Result<()> {
        if let Some(session) = self.capture.recorder.take() {
            session.finish(self.capture.health)?;
            self.storage.finish(&self.current.take().unwrap())?;
        }
        Ok(())
    }

    fn step(&mut self, now: u64, frame: Option<CanFrame>, metrics: Metrics) -> Result<()> {
        if now < self.now {
            return Err("Virtual CAN input must follow arrival order.".into());
        }
        self.now = now;
        let lost = self.capture.health.lost();
        let changed = metrics.bus != self.capture.health.latest.bus;
        self.capture.update_health(metrics);
        if self.capture.health.lost() > lost {
            eprintln!("Dropped frames · {}", self.capture.health.description());
        }
        if changed && metrics.bus_down() {
            eprintln!("Bus unavailable · {}", self.capture.health.description());
        }
        if self.count > 0
            && (self.count >= self.options.frames
                || now.saturating_sub(self.from) / 1_000_000 >= self.options.seconds)
        {
            self.finalize()?;
        }
        let capturing = self.capture.incidents.state.capturing;
        if let Some(frame) = frame {
            if self.current.is_none() {
                self.begin()?;
            }
            self.capture.receive_at(&self.options.interface, now, frame);
            self.count += 1;
        } else {
            self.capture.advance(now);
        }
        if let Some(e) = self.capture.failure.take() {
            return Err(e.into());
        }
        if let Some(session) = self.capture.recorder.as_mut() {
            session.flush_if_due()?;
        }
        if capturing != self.capture.incidents.state.capturing {
            eprintln!(
                "Protected incident · {:?} · {}",
                self.capture.incidents.state.path,
                if capturing { "finished" } else { "triggered" }
            );
        }
        if capturing != self.capture.incidents.state.capturing
            || now.saturating_sub(self.last_check) >= 250_000
            || self.count != 0 && self.count.is_multiple_of(256)
        {
            self.last_check = now;
            let bytes = self.storage.check(self.current.as_deref(), false)?;
            if self.count > 0 && bytes >= self.options.quota / 2 {
                self.finalize()?;
            }
        }
        Ok(())
    }
    fn finish(mut self, work: Result<()>) -> Result<()> {
        let clips = self.capture.incidents.stop(self.now);
        if let Err(e) = &work {
            self.capture.fail("premature_end", e.to_string());
        }
        let segment = self.finalize();
        let quota = if segment.is_ok() && work.is_ok() {
            self.storage.check(None, false)
        } else {
            Ok(0)
        };
        eprintln!(
            "Stopped {} · {}",
            self.options.interface,
            self.capture.health.description()
        );
        work?;
        clips?;
        segment?;
        quota?;
        Ok(())
    }
    fn done(&self, us: u64) -> bool {
        STOP.load(Ordering::Relaxed) || self.options.duration.is_some_and(|n| us / 1_000_000 >= n)
    }
    fn simulate(&mut self, mut file: crate::recording::reader::Capture) -> Result<()> {
        let started = Instant::now();
        let limit = self
            .options
            .duration
            .map_or(u64::MAX, |seconds| seconds.saturating_mul(1_000_000));
        let mut seen = false;
        for i in 0..file.info().groups[0].records {
            let (at, bus, mut frame) = file.simulated(i)?;
            if bus != self.options.interface {
                continue;
            }
            let target = at.min(limit);
            if self.options.realtime {
                loop {
                    let elapsed = started.elapsed().as_micros() as u64;
                    if STOP.load(Ordering::Relaxed) || elapsed >= target {
                        break;
                    }
                    if seen && elapsed.saturating_sub(self.now) >= 10_000 {
                        self.step(elapsed, None, Metrics::default())?;
                    }
                    std::thread::sleep(Duration::from_micros((target - elapsed).min(10_000)));
                }
            }
            if seen && !STOP.load(Ordering::Relaxed) && at >= limit && target > self.now {
                self.step(target, None, Metrics::default())?;
            }
            if self.done(at) {
                break;
            }
            if frame.meta.event == Kind::Unknown {
                frame.meta.event = Kind::Rx;
            }
            self.step(at, Some(frame), Metrics::default())?;
            seen = true;
        }
        if !seen && !STOP.load(Ordering::Relaxed) {
            return Err("No virtual frames matched the selected interface.".into());
        }
        Ok(())
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    async fn live(&mut self, mut socket: CaptureSocket) -> Result<()> {
        let start = Instant::now();
        let mut clock = Clock::default();
        #[cfg(target_os = "linux")]
        let mut next_link_check = 0;
        let interface = self.options.interface.clone();
        let disconnected = |error| format!("Disconnected from {interface}: {error}");
        loop {
            let now = start.elapsed().as_micros() as u64;
            if self.done(now) {
                #[cfg(target_os = "linux")]
                socket.check_link().map_err(disconnected)?;
                return Ok(());
            }
            let incoming =
                tokio::time::timeout(Duration::from_millis(100), socket.read_frame()).await;
            let now = start.elapsed().as_micros() as u64;
            let frame = match incoming {
                Ok(Ok(mut frame)) => {
                    clock.application(&mut frame, now);
                    Some(frame)
                }
                Ok(Err(e)) => {
                    return Err(disconnected(e).into());
                }
                Err(_) => None,
            };
            #[cfg(target_os = "linux")]
            if now >= next_link_check {
                socket.check_link().map_err(disconnected)?;
                next_link_check = now + 100_000;
            }
            self.step(now, frame, socket.metrics_snapshot())?;
        }
    }
}

pub fn record(args: Vec<OsString>) -> Result<()> {
    let options = Options::parse(args)?;
    let profile = recording_profile(&options.project)?;
    let capture = configure(&options, &profile)?;
    eprintln!(
        "Receive only · interface {} · {} · {} · triggers {} · quota {} bytes",
        options.interface,
        profile.scope.label(),
        profile.format,
        options.triggers,
        options.quota
    );
    if options.check {
        return Ok(());
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        extern "C" fn stop(_: libc::c_int) {
            STOP.store(true, Ordering::Relaxed);
        }
        // SAFETY: process-only CLI handler does one lock-free atomic store.
        for signal in [libc::SIGINT, libc::SIGTERM] {
            if unsafe { libc::signal(signal, stop as *const () as libc::sighandler_t) }
                == libc::SIG_ERR
            {
                return Err(std::io::Error::last_os_error().into());
            }
        }
    }
    if let Some(input) = &options.simulate {
        let file = crate::recording::reader::Capture::open(input, &STOP)?;
        if file.info().version != "candump" {
            return Err("Choose a candump log for virtual input.".into());
        }
        let epoch = file.info().start_time_ns.parse()?;
        let mut run = Run::start(options, profile, capture, epoch)?;
        let work = run.simulate(file);
        return run.finish(work);
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(async {
                #[cfg(target_os = "linux")]
                let open = CaptureSocket::open(&options.interface);
                #[cfg(target_os = "macos")]
                let open = CaptureSocket::open_reader(&options.interface);
                let socket = open
                    .await
                    .map_err(|e| format!("Cannot open {}: {e}", options.interface))?;
                let epoch = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64;
                let mut run = Run::start(options, profile, capture, epoch)?;
                let work = run.live(socket).await;
                run.finish(work)
            })
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    Err(
        "Live headless recording requires Linux SocketCAN or macOS canserver. Use --simulate for local fixtures."
            .into(),
    )
}
