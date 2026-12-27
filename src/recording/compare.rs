//! Deterministic comparison of two raw event streams. UI and CLI deliberately
//! use the entire files, independent of the viewer's current display filter.
use super::{offline::Selection, reader::Capture};
use crate::{
    can_parser::CanParser,
    incident::{Info, Marker},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Serialize)]
pub struct Options {
    pub anchor: String,
    pub signal: String,
    pub rising: f64,
    pub tolerance_us: u64,
    pub max_gap_us: u64,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            anchor: "can0/123".into(),
            signal: String::new(),
            rising: 0.,
            tolerance_us: 1000,
            max_gap_us: 0,
        }
    }
}

#[derive(Clone, PartialOrd, Ord, PartialEq, Eq, Serialize)]
struct Key {
    interface: String,
    bus: Option<u64>,
    id: String,
    extended: bool,
    remote: bool,
    fd: bool,
}
impl Key {
    fn label(&self) -> String {
        format!(
            "{}{}/{}{}{}",
            self.interface,
            self.bus.map_or(String::new(), |b| format!(":{b}")),
            self.id,
            if self.remote { " RTR" } else { "" },
            if self.fd { " FD" } else { "" }
        )
    }
}

#[derive(Serialize, Default, Clone, Copy)]
pub struct At {
    pub us: i64,
    pub group: usize,
    pub record: u64,
}
struct Run {
    epoch: i128,
    events: BTreeMap<Key, Vec<At>>,
    first: i64,
    last: i64,
    anchor: Option<(At, i128)>,
    loss: Option<String>,
}

fn loss(path: &Path) -> Option<String> {
    let trigger = path.with_extension("trigger.json");
    if trigger.exists() {
        match Info::read(path) {
            Some(i)
                if i.complete
                    && i.gaps.is_empty()
                    && !i.short_post
                    && !i.reduced_history
                    && i.omitted_notes == 0 => {}
            _ => return Some("Incomplete incident or unreadable trigger metadata".into()),
        }
    }
    let log = path.with_extension("capture.jsonl");
    if !log.exists() {
        return None;
    }
    let Ok(file) = File::open(log) else {
        return Some("Unreadable capture summary".into());
    };
    let mut finished = false;
    for line in BufReader::new(file).lines() {
        let Some(e) = line
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        else {
            return Some("Damaged capture summary".into());
        };
        if e["incomplete"] == true
            || e["local_loss"].as_u64().unwrap_or(0) > 0
            || e["service_loss"].as_u64().unwrap_or(0) > 0
            || matches!(
                e["event"].as_str(),
                Some("loss" | "premature_end" | "write_failure")
            )
        {
            return Some("Recording loss or interruption".into());
        }
        finished = e["event"] == "finish";
    }
    (!finished).then(|| "Unfinalised capture summary".into())
}

fn read(path: &Path, o: &Options, parser: &CanParser, cancel: &AtomicBool) -> Result<Run> {
    let (channel, id) = o
        .anchor
        .rsplit_once('/')
        .ok_or("Use interface/123 or interface/00000123.")?;
    if !matches!(id.len(), 3 | 8)
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || u32::from_str_radix(id, 16).unwrap() > if id.len() == 3 { 0x7ff } else { 0x1fff_ffff }
        || !o.rising.is_finite()
    {
        return Err("Use a legal 3- or 8-digit hex ID and finite threshold.".into());
    }
    if !o.signal.is_empty() && parser.dbc().is_none() {
        return Err("Load a DBC for signal alignment.".into());
    }
    let mut file = Capture::open(path, cancel)?;
    let mut run = Run {
        epoch: file
            .info()
            .start_time_ns
            .parse()
            .map_err(|_| "Invalid recording epoch")?,
        events: BTreeMap::new(),
        first: i64::MAX,
        last: i64::MIN,
        anchor: None,
        loss: loss(path),
    };
    let mut matches = BTreeSet::new();
    let mut candidates = Vec::new();
    let mut count = 0usize;
    Selection::default().visit(&mut file, parser, cancel, |pos, row| {
        let Some(f) = row.frame else { return Ok(()) };
        if f.is_error() || f.meta.event.attempt() {
            return Ok(());
        }
        count += 1;
        if count > 2_000_000 {
            return Err("Compare up to two million events in each capture.".into());
        }
        let key = Key {
            interface: row.interface,
            bus: row.bus,
            id: if f.is_extended() {
                format!("{:08X}", f.id())
            } else {
                format!("{:03X}", f.id())
            },
            extended: f.is_extended(),
            remote: f.is_rtr(),
            fd: f.fd_flags.is_some(),
        };
        let at = At {
            us: pos.us,
            group: pos.group,
            record: pos.index,
        };
        run.first = run.first.min(pos.us);
        run.last = run.last.max(pos.us);
        if !key.remote
            && id.eq_ignore_ascii_case(&key.id)
            && (channel == key.interface
                || key
                    .bus
                    .is_some_and(|b| channel == format!("{}:{b}", key.interface)))
        {
            matches.insert(key.clone());
            let sample = row
                .samples
                .iter()
                .find(|s| s.name == o.signal)
                .map(|s| s.value);
            candidates.push((at, pos.ns, sample));
        }
        run.events.entry(key).or_default().push(at);
        Ok(())
    })?;
    if matches.len() > 1 {
        run.loss = Some(
            "Ambiguous alignment. Specify interface:bus/ID or choose a unique frame format.".into(),
        );
    }
    for events in run.events.values_mut() {
        events.sort_by_key(|a| (a.us, a.group, a.record));
    }
    candidates.sort_by_key(|(at, ns, _)| (*ns, at.group, at.record));
    let mut previous = None;
    for (at, ns, sample) in candidates {
        if o.signal.is_empty()
            || previous.is_some_and(|v| v < o.rising) && sample.is_some_and(|v| v >= o.rising)
        {
            run.anchor = Some((at, ns));
            break;
        }
        previous = sample;
    }
    if run.first < run.last && run.last.checked_sub(run.first).is_none() {
        return Err("Time span exceeds comparison range.".into());
    }
    Ok(run)
}

#[derive(Default, Serialize)]
pub struct Stats {
    pub count: usize,
    first: Option<At>,
    last: Option<At>,
    pub min_us: Option<u64>,
    pub mean_us: Option<f64>,
    pub max_us: Option<u64>,
    pub worst_end: Option<At>,
}
fn stats(events: Option<&Vec<At>>, base: i64, range: [i64; 2]) -> Stats {
    let all = events.map_or(&[][..], Vec::as_slice);
    let slice = &all[all.partition_point(|e| e.us - base < range[0])
        ..all.partition_point(|e| e.us - base <= range[1])];
    let mut s = Stats {
        count: slice.len(),
        first: slice.first().copied(),
        last: slice.last().copied(),
        ..Default::default()
    };
    if slice.len() > 1 {
        for pair in slice.windows(2) {
            let gap = pair[1].us.abs_diff(pair[0].us);
            s.min_us = Some(s.min_us.map_or(gap, |m| m.min(gap)));
            if s.max_us.is_none_or(|m| gap > m) {
                s.max_us = Some(gap);
                s.worst_end = Some(pair[1]);
            }
        }
        s.mean_us =
            Some(slice[0].us.abs_diff(slice.last().unwrap().us) as f64 / (slice.len() - 1) as f64);
    }
    s
}

#[derive(Serialize)]
pub struct Metric {
    key: Key,
    pub label: String,
    pub reference: Stats,
    pub candidate: Stats,
    pub violations: Vec<&'static str>,
    pub limit_us: Option<u64>,
    pub evidence_us: i64,
}
#[derive(Serialize)]
pub struct Report {
    pub result: &'static str,
    pub reasons: Vec<String>,
    pub options: Options,
    pub alignment: [Option<At>; 2],
    pub offset_ns: Option<i128>,
    pub overlap_us: Option<[i64; 2]>,
    pub excluded_us: Option<[[i64; 2]; 2]>,
    pub metrics: Vec<Metric>,
    pub excerpt_us: Option<[i64; 2]>,
    pub markers: Vec<Marker>,
}
impl Report {
    pub fn json(&self) -> Result<String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let text = self.json()?;
        let mut out =
            File::create_new(path).map_err(|e| format!("Choose a new JSON destination: {e}"))?;
        out.write_all(text.as_bytes()).map_err(|e| e.to_string())
    }
    pub fn exit(&self) -> i32 {
        match self.result {
            "pass" => 0,
            "fail" => 1,
            _ => 2,
        }
    }
}

pub fn compare(
    reference: &Path,
    candidate: &Path,
    options: Options,
    parser: &CanParser,
    cancel: &AtomicBool,
) -> Result<Report> {
    let a = read(reference, &options, parser, cancel)?;
    let b = read(candidate, &options, parser, cancel)?;
    let mut report = Report {
        result: "inconclusive",
        reasons: Vec::new(),
        alignment: [a.anchor.map(|(at, _)| at), b.anchor.map(|(at, _)| at)],
        options,
        offset_ns: None,
        overlap_us: None,
        excluded_us: None,
        metrics: Vec::new(),
        excerpt_us: None,
        markers: Vec::new(),
    };
    for (role, r) in [("Reference", &a), ("Candidate", &b)] {
        if let Some(problem) = &r.loss {
            report.reasons.push(format!("{role} · {problem}"));
        }
        if r.anchor.is_none() {
            report
                .reasons
                .push(format!("{role} · no matching alignment event"));
        }
    }
    let (Some((left, left_ns)), Some((right, right_ns))) = (a.anchor, b.anchor) else {
        return Ok(report);
    };
    report.offset_ns = Some(b.epoch - a.epoch + right_ns - left_ns);
    let start = (a.first - left.us).max(b.first - right.us);
    let end = (a.last - left.us).min(b.last - right.us);
    if start >= end {
        report
            .reasons
            .push("No positive-duration overlap after alignment".into());
        return Ok(report);
    }
    let range = [start, end];
    report.overlap_us = Some(range);
    report.excluded_us = Some([
        [start - (a.first - left.us), a.last - left.us - end],
        [start - (b.first - right.us), b.last - right.us - end],
    ]);
    if !report.reasons.is_empty() {
        return Ok(report);
    }
    let keys = a
        .events
        .keys()
        .chain(b.events.keys())
        .collect::<BTreeSet<_>>();
    let o = &report.options;
    for key in keys {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Comparison cancelled.".into());
        }
        let x = stats(a.events.get(key), left.us, range);
        let y = stats(b.events.get(key), right.us, range);
        if x.count == 0 && y.count == 0 {
            continue;
        }
        let mut violations = Vec::new();
        let mut evidence = y
            .first
            .map_or_else(|| right.us + (x.first.unwrap().us - left.us), |e| e.us);
        let mut limit = x.max_us.map(|n| n.saturating_add(o.tolerance_us));
        if o.max_gap_us != 0 {
            limit = Some(limit.map_or(o.max_gap_us, |n| n.min(o.max_gap_us)));
        }
        if y.count == 0 {
            violations.push("missing ID");
        } else if x.count == 0 {
            violations.push("new ID");
        } else {
            if let (Some(m), Some(n)) = (x.mean_us, y.mean_us)
                && n > m + o.tolerance_us as f64
            {
                violations.push("mean cycle increased");
            }
            if let (Some(max), Some(n)) = (limit, y.max_us)
                && n > max
            {
                violations.push("gap exceeded limit");
                evidence = y.worst_end.unwrap().us;
            }
            if let Some(max) = limit
                && x.count >= 2
            {
                let first = y.first.unwrap().us - right.us;
                let last = y.last.unwrap().us - right.us;
                let initial = (x.first.unwrap().us - left.us - start) as u64;
                let trailing = (end - (x.last.unwrap().us - left.us)) as u64;
                if (first - start) as u64 > max.max(initial.saturating_add(o.tolerance_us)) {
                    violations.push("late first frame");
                }
                if (end - last) as u64 > max.max(trailing.saturating_add(o.tolerance_us)) {
                    violations.push("early loss of traffic");
                    evidence = y.last.unwrap().us;
                }
            }
        }
        let label = key.label();
        if !violations.is_empty() {
            report.markers.push(Marker {
                time_us: evidence.into(),
                reason: format!("{label} · {}", violations.join(", ")),
            });
        }
        report.metrics.push(Metric {
            key: key.clone(),
            label,
            reference: x,
            candidate: y,
            violations,
            limit_us: limit,
            evidence_us: evidence,
        });
    }
    report.metrics.sort_by_key(|m| m.violations.is_empty());
    report.result = if report.markers.is_empty() {
        "pass"
    } else {
        "fail"
    };
    report.markers.push(Marker {
        time_us: right.us.into(),
        reason: "Alignment event".into(),
    });
    report.markers.sort_by_key(|m| m.time_us);
    let lo = report
        .markers
        .iter()
        .map(|m| m.time_us as i64)
        .min()
        .unwrap();
    let hi = report
        .markers
        .iter()
        .map(|m| m.time_us as i64)
        .max()
        .unwrap();
    report.excerpt_us = Some([
        lo.saturating_sub(50000).max(right.us + start),
        hi.saturating_add(50000).min(right.us + end),
    ]);
    Ok(report)
}

pub fn excerpt(source: &Path, path: &Path, report: &Report, cancel: &AtomicBool) -> Result<()> {
    let Some([lo, hi]) = report.excerpt_us else {
        return Err("There is no comparable interval.".into());
    };
    let mut capture = Capture::open(source, cancel)?;
    let selection = Selection {
        markers: report.markers.clone(),
        ..Default::default()
    };
    selection.slice(
        &mut capture,
        &CanParser::default(),
        source,
        path,
        (lo, hi),
        cancel,
    )
}

pub const COMPARE_USAGE: &str = "Usage: cydervis compare REFERENCE CANDIDATE --align can0/123 [--dbc FILE --signal Message.Name --rising VALUE] [--tolerance-us 1000] [--max-gap-us N] [--json NEW.json] [--excerpt NEW.mf4]";

pub fn cli(args: Vec<std::ffi::OsString>) -> Result<i32> {
    let mut args = args.into_iter();
    let usage = COMPARE_USAGE;
    let reference = PathBuf::from(args.next().ok_or(usage)?);
    let candidate = PathBuf::from(args.next().ok_or(usage)?);
    let mut o = Options {
        anchor: String::new(),
        ..Default::default()
    };
    let mut parser = CanParser::new();
    let (mut output, mut evidence) = (None, None);
    let mut rising = false;
    while let Some(flag) = args.next() {
        let arg = args.next().ok_or(usage)?;
        let s = arg.to_str().ok_or(usage)?;
        match flag.to_str().ok_or(usage)? {
            "--align" => o.anchor = s.into(),
            "--signal" => o.signal = s.into(),
            "--rising" => {
                o.rising = s.parse().map_err(|_| usage)?;
                rising = true;
            }
            "--max-gap-us" => o.max_gap_us = s.parse().map_err(|_| usage)?,
            "--tolerance-us" => o.tolerance_us = s.parse().map_err(|_| usage)?,
            "--json" => output = Some(PathBuf::from(arg)),
            "--excerpt" => evidence = Some(PathBuf::from(arg)),
            "--dbc" => parser.open_dbc(s.into()).map_err(|e| e.to_string())?,
            _ => return Err(usage.into()),
        }
    }
    if o.anchor.is_empty() || (rising && o.signal.is_empty()) {
        return Err(usage.into());
    }
    let cancel = AtomicBool::new(false);
    let report = compare(&reference, &candidate, o, &parser, &cancel)?;
    if let Some(path) = output {
        report.save(&path)?;
    }
    if let Some(path) = evidence
        && report.excerpt_us.is_some()
    {
        excerpt(&candidate, &path, &report, &cancel)?;
    }
    println!("{}", report.json()?);
    Ok(report.exit())
}
