mod candump;
pub(crate) mod compare;
#[cfg(test)]
mod fd_tests;
mod mf4;
mod offline;
#[cfg(test)]
pub(crate) fn export_test_csv(
    capture: &mut reader::Capture,
    parser: &CanParser,
    path: &std::path::Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> String {
    let mut selection =
        offline::Selection::build(capture, parser, &Default::default(), cancel).unwrap();
    selection.structured = true;
    let destination = path.with_extension("csv");
    selection
        .export(capture, parser, path, &destination, cancel)
        .unwrap();
    std::fs::read_to_string(destination).unwrap()
}
pub(crate) mod reader;
mod replay;
pub(crate) mod session;
pub(crate) mod viewer;

use crate::frame::CanFrame;
use crate::{
    can_parser::{Branch, CanParser},
    timestamps::Origin,
    trace_filter::TraceFilter,
};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Integer {
    Unsigned(u64),
    Signed(i64),
}
impl std::fmt::Display for Integer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Signed(n) => n.fmt(f),
            Self::Unsigned(n) => n.fmt(f),
        }
    }
}

pub struct DecodedSignal {
    pub integer: Option<Integer>,
    pub name: String,
    pub value: f64,
    pub unit: String,
}

impl DecodedSignal {
    fn number(&self) -> String {
        self.integer
            .map_or_else(|| self.value.to_string(), |n| n.to_string())
    }
    fn mdf_type(&self) -> u8 {
        match self.integer {
            Some(Integer::Unsigned(_)) => 0,
            Some(Integer::Signed(_)) => 2,
            None => 4,
        }
    }
    fn bytes(&self) -> [u8; 8] {
        match self.integer {
            Some(Integer::Unsigned(n)) => n.to_le_bytes(),
            Some(Integer::Signed(n)) => n.to_le_bytes(),
            None => self.value.to_le_bytes(),
        }
    }
}

struct Record<'a> {
    fd_flags: Option<u8>,
    rates: Option<crate::fd::Rates>,
    meta: crate::provenance::Metadata,
    timestamp_us: u64,
    interface: &'a str,
    id: u32,
    extended: bool,
    remote: bool,
    error: bool,
    dlc: usize,
    data: &'a [u8],
    message: String,
    branch: Branch,
    signals: Vec<DecodedSignal>,
}

pub struct Recorder {
    events: Option<BufWriter<File>>,
    raw: Option<BufWriter<Box<dyn Write + Send>>>,
    decoded: Option<BufWriter<File>>,
    mf4: Option<mf4::Mf4Writer>,
    parser: CanParser,
    decode: bool,
    pub paths: Vec<PathBuf>,
    last_flush: Instant,
    origin: Origin,
}

impl Recorder {
    /// mode: 0 raw, 1 decoded, 2 both. File creation never overwrites a recording.
    pub fn start(
        directory: &Path,
        mode: i32,
        format: &str,
        parser: CanParser,
        origin: Origin,
    ) -> Result<Self, String> {
        if !directory.is_dir() {
            return Err("Choose an existing recording directory.".into());
        }
        if !(0..=2).contains(&mode) || !["csv", "mf4"].contains(&format) {
            return Err("Invalid recording mode or format.".into());
        }
        if mode != 0 && parser.dbc().is_none() {
            return Err("Load a DBC before recording decoded signals.".into());
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let prefix = format!("cydervis-{stamp}-{}", std::process::id());
        let mut paths = Vec::new();
        let mut reserve = |suffix: &str| -> Result<(PathBuf, File), String> {
            let path = directory.join(format!("{prefix}-{suffix}.{format}"));
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
            paths.push(path.clone());
            Ok((path, file))
        };
        let mut raw = None;
        let mut decoded = None;
        let mut raw_mf4 = None;
        let mut decoded_mf4 = None;
        let result = (|| {
            if mode != 1 {
                let (_, file) = reserve("raw")?;
                if format == "csv" {
                    raw = Some(BufWriter::new(Box::new(file) as Box<dyn Write + Send>));
                } else {
                    raw_mf4 = Some(file);
                }
            }
            if mode != 0 {
                let (_, file) = reserve("decoded")?;
                if format == "csv" {
                    decoded = Some(BufWriter::new(file));
                } else {
                    decoded_mf4 = Some(file);
                }
            }
            if let Some(file) = &mut raw {
                csv_row(file, &["Time", "Name", "Value"]).map_err(|e| e.to_string())?;
            }
            if let Some(file) = &mut decoded {
                csv_row(file, &["Time", "Name", "Value"]).map_err(|e| e.to_string())?;
            }
            let mf4 = if format == "mf4" {
                Some(mf4::Mf4Writer::start(
                    raw_mf4.take(),
                    decoded_mf4.take(),
                    origin.epoch_ns,
                    origin.offset_us,
                )?)
            } else {
                None
            };
            Ok(mf4)
        })();
        match result {
            Ok(mf4) => {
                let events = if format == "csv" || mode == 1 {
                    let mut log = BufWriter::new(
                        File::create_new(paths[0].with_extension("events.csv"))
                            .map_err(|e| format!("Cannot create event log: {e}"))?,
                    );
                    csv_row(
                        &mut log,
                        &[
                            "Time",
                            "Interface",
                            "Direction",
                            "Event",
                            "Clock",
                            "Change",
                            "Frame",
                        ],
                    )
                    .map_err(|e| e.to_string())?;
                    Some(log)
                } else {
                    None
                };
                let mut recorder = Self {
                    events,
                    raw,
                    decoded,
                    mf4,
                    parser,
                    decode: mode != 0,
                    paths,
                    last_flush: Instant::now(),
                    origin,
                };
                recorder.flush()?;
                Ok(recorder)
            }
            Err(error) => {
                drop(raw);
                drop(decoded);
                drop(raw_mf4);
                drop(decoded_mf4);
                for path in paths {
                    let _ = std::fs::remove_file(path);
                }
                Err(error)
            }
        }
    }

    pub(crate) fn bind_bus(&mut self, name: &str, slot: u8) {
        if let Some(mf4) = &mut self.mf4 {
            mf4.bind_bus(name, slot);
        }
    }
    pub fn record(
        &mut self,
        frame: &CanFrame,
        interface: &str,
        filter: Option<&TraceFilter>,
    ) -> Result<bool, String> {
        if filter.is_some_and(|filter| !filter.matches(frame, interface)) {
            return Ok(false);
        }
        let decoding = if self.decode && !frame.meta.event.attempt() {
            self.parser.decode_for_recording(frame)
        } else {
            Default::default()
        };
        let (message, signals) = decoding.measurements.unwrap_or_default();
        let record = Record {
            fd_flags: frame.fd_flags,
            rates: frame.rates,
            meta: frame.meta,
            timestamp_us: frame.timestamp().unwrap_or_default(),
            interface,
            id: frame.id(),
            extended: frame.is_extended(),
            remote: frame.is_rtr(),
            error: frame.is_error(),
            dlc: frame.dlc(),
            data: frame.data(),
            message,
            branch: decoding.branch,
            signals,
        };
        if let Some(log) = &mut self.events {
            let stamp = csv_seconds(self.origin.timestamp_us(record.timestamp_us));
            let raw_value = candump_value(
                record.id,
                record.extended,
                record.remote,
                record.error,
                record.dlc,
                record.data,
                record.fd_flags,
            );
            let meta = frame.meta;
            csv_row(
                log,
                &[
                    &stamp,
                    interface,
                    meta.event.direction(),
                    meta.event.text(),
                    meta.source.text(),
                    meta.change.text(),
                    &raw_value,
                ],
            )
            .map_err(|e| e.to_string())?;
            if meta.event.attempt() {
                self.flush_if_due()?;
                return Ok(true);
            }
            if let Some(raw) = &mut self.raw {
                csv_row(raw, &[&stamp, "Raw Frame", &raw_value]).map_err(|e| e.to_string())?;
            }
            if let Some(decoded) = &mut self.decoded {
                if record.signals.is_empty()
                    || (self.raw.is_none() && record.branch != Branch::Plain)
                {
                    csv_row(decoded, &[&stamp, "Raw Frame", &raw_value])
                        .map_err(|e| e.to_string())?;
                }
                for signal in &record.signals {
                    let name = format!("{}.{}", record.message, signal.name);
                    let value = with_unit(signal.number(), &signal.unit);
                    csv_row(decoded, &[&stamp, &name, &value]).map_err(|e| e.to_string())?;
                }
                if let Some(reason) = record.branch.warning() {
                    csv_row(decoded, &[&stamp, "DBC warning", reason])
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        if let Some(mf4) = &mut self.mf4 {
            mf4.record(&record)?;
        }
        self.flush_if_due()?;
        Ok(true)
    }

    #[cfg(test)]
    pub fn simulate_full_disk(&mut self) {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(
                    std::io::ErrorKind::StorageFull,
                    "disk full",
                ))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        self.raw = Some(BufWriter::with_capacity(1, Box::new(Full)));
    }

    pub fn flush_if_due(&mut self) -> Result<(), String> {
        if self.last_flush.elapsed().as_millis() >= 250 {
            self.flush()?;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> Result<(), String> {
        if let Some(log) = &mut self.events {
            log.flush().map_err(|e| e.to_string())?;
        }
        if let Some(raw) = &mut self.raw {
            raw.flush().map_err(|e| e.to_string())?;
        }
        if let Some(decoded) = &mut self.decoded {
            decoded.flush().map_err(|e| e.to_string())?;
        }
        if let Some(mf4) = &mut self.mf4 {
            mf4.flush()?;
        }
        self.last_flush = Instant::now();
        Ok(())
    }

    pub fn finish(&mut self) -> Result<(), String> {
        self.flush()?;
        if let Some(mut mf4) = self.mf4.take() {
            mf4.finish()?;
        }
        Ok(())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

fn csv_row(output: &mut impl Write, fields: &[&str]) -> std::io::Result<()> {
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            write!(output, ",")?;
        }
        write!(output, "\"{}\"", field.replace('"', "\"\""))?;
    }
    writeln!(output)
}

fn csv_seconds(us: i128) -> String {
    let sign = if us < 0 { "-" } else { "" };
    let us = us.unsigned_abs();
    format!("{sign}{}.{:06}", us / 1_000_000, us % 1_000_000)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn with_unit(value: String, unit: &str) -> String {
    if unit.is_empty() || value == "N/A" {
        value
    } else {
        format!("{value} {unit}")
    }
}

fn candump_value(
    id: u32,
    extended: bool,
    remote: bool,
    error: bool,
    dlc: usize,
    payload: &[u8],
    fd_flags: Option<u8>,
) -> String {
    let id = if error {
        format!("{:08X}", id | 0x2000_0000)
    } else if extended {
        format!("{id:08X}")
    } else {
        format!("{id:03X}")
    };
    if remote {
        if dlc > 8 {
            return format!("{id}#R8_{dlc:X}");
        }
        return format!("{id}#R{dlc}");
    }
    let payload: String = payload.iter().map(|byte| format!("{byte:02X}")).collect();
    if let Some(flags) = fd_flags {
        format!("{id}##{flags:X}{payload}")
    } else if dlc > 8 {
        format!("{id}#{payload}_{dlc:X}")
    } else {
        format!("{id}#{payload}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn multiplex_exports_and_raw_replay_agree_across_branches() {
        use std::sync::atomic::AtomicBool;
        let folder = tempfile::tempdir().unwrap();
        let mut parser = CanParser::new();
        parser.open_dbc("tests/multiplex.dbc".into()).unwrap();
        let cancelled = AtomicBool::new(false);
        let mut csv =
            Recorder::start(folder.path(), 2, "csv", parser.clone(), Origin::default()).unwrap();
        let mut mf4 =
            Recorder::start(folder.path(), 2, "mf4", parser.clone(), Origin::default()).unwrap();
        let mut only =
            Recorder::start(folder.path(), 1, "mf4", parser.clone(), Origin::default()).unwrap();
        for (i, data) in [
            &[0, 42, 7, 0, 0, 0, 0, 0][..],
            &[1, 99, 8, 0, 0, 0, 0, 0],
            &[0, 43, 9, 0, 0, 0, 0, 0],
            &[1, 98, 10, 0, 0, 0, 0, 0],
            &[9, 77, 11, 0, 0, 0, 0, 0],
            &[0, 42],
        ]
        .into_iter()
        .enumerate()
        {
            let mut frame = CanFrame::new(0x123, data).unwrap();
            frame.set_timestamp(Some(i as u64 * 10_000));
            for writer in [&mut csv, &mut mf4, &mut only] {
                writer.record(&frame, "can0", None).unwrap();
            }
        }
        for writer in [&mut csv, &mut mf4, &mut only] {
            writer.finish().unwrap();
        }
        let text = std::fs::read_to_string(&csv.paths[1]).unwrap();
        assert_eq!(text.matches("Mux.A").count(), 2);
        assert_eq!(text.matches("Mux.B").count(), 2);
        assert_eq!(text.matches("Mux.Common").count(), 5);
        assert!(text.contains("Unknown selector") && text.contains("Short multiplexed"));
        assert!(text.contains("123#002A\""));
        let mut raw = reader::Capture::open(&mf4.paths[0], &cancelled).unwrap();
        let selection =
            offline::Selection::build(&mut raw, &parser, &Default::default(), &cancelled).unwrap();
        assert_eq!(selection.non_decoded, 1);
        let mut replay = Vec::new();
        selection
            .csv(&mut raw, &parser, &mut replay, &cancelled)
            .unwrap();
        assert_eq!(String::from_utf8(replay).unwrap(), text);
        let decoded = reader::Capture::open(&mf4.paths[1], &cancelled).unwrap();
        let groups = &decoded.info().groups;
        assert_eq!(groups.len(), 3);
        for (i, name) in ["Mux.A", "Mux.B"].into_iter().enumerate() {
            assert_eq!(groups[i].records, 2);
            assert!(groups[i].columns.iter().any(|s| s == name));
        }
        assert_eq!(groups[2].records, 1);
        let standalone = reader::Capture::open(&only.paths[0], &cancelled).unwrap();
        assert_eq!(
            standalone
                .info()
                .groups
                .iter()
                .find(|g| g.kind == "can")
                .unwrap()
                .records,
            6
        );
        if let Some(python) = std::env::var_os("CYDERVIS_MUX_VERIFY_PYTHON") {
            let output = Command::new(python)
                .arg("tests/verify_multiplex.py")
                .args(&mf4.paths)
                .arg(&csv.paths[1])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    #[test]
    fn unsupported_multiplex_preserves_raw_decoded_only_capture() {
        let mut parser = CanParser::new();
        parser
            .open_dbc("tests/multiplex-extended.dbc".into())
            .unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut writer =
            Recorder::start(folder.path(), 1, "mf4", parser.clone(), Origin::default()).unwrap();
        let frame = CanFrame::new(0x123, &[1, 99, 0, 0, 0, 0, 0, 0]).unwrap();
        writer.record(&frame, "can0", None).unwrap();
        writer.finish().unwrap();
        let mut file =
            reader::Capture::open(&writer.paths[0], &std::sync::atomic::AtomicBool::new(false))
                .unwrap();
        let row = file.row(0, 0, &parser).unwrap();
        assert_eq!(row.frame.unwrap().data(), frame.data());
        assert!(row.message.is_none());
        assert!(row.signal_rows[1][2].contains("Unsupported multiplex"));
    }

    #[test]
    fn csv_and_mf4_use_the_selected_epoch_in_raw_and_decoded_files() {
        use crate::timestamps::{Epoch, Timeline};
        use std::sync::atomic::AtomicBool;
        let directory = std::env::temp_dir().join(format!("cyder epochs {}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let mut timeline = Timeline::new(1_710_000_000_000_000_000);
        timeline.start_recording(3_600_000_000);
        let mut mf4_paths = Vec::new();
        for epoch in [Epoch::System, Epoch::Application, Epoch::Recording] {
            timeline.epoch = epoch;
            for format in ["csv", "mf4"] {
                let mut parser = CanParser::new();
                parser.open_dbc("tests/transmit.dbc".into()).unwrap();
                let mut recorder =
                    Recorder::start(&directory, 2, format, parser, timeline.origin()).unwrap();
                for stamp in [3_599_999_000, 3_600_005_000, 3_600_006_000] {
                    let mut frame =
                        CanFrame::new_eff(0x10302, &[0x6f, 0x12, 0x83, 0x3a, 11, 1, 0, 0]).unwrap();
                    frame.set_timestamp(Some(stamp));
                    recorder.record(&frame, "can0", None).unwrap();
                }
                recorder.finish().unwrap();
                for path in &recorder.paths {
                    if format == "csv" {
                        let text = std::fs::read_to_string(path).unwrap();
                        let first = text.lines().nth(1).unwrap().split(',').next().unwrap();
                        assert_eq!(
                            first,
                            format!(
                                "\"{}\"",
                                csv_seconds(timeline.origin().timestamp_us(3_599_999_000))
                            )
                        );
                    } else {
                        mf4_paths.push(path.clone());
                        let cancelled = AtomicBool::new(false);
                        let mut capture = reader::Capture::open(path, &cancelled).unwrap();
                        assert_eq!(
                            capture.info().start_time_ns,
                            timeline.origin().epoch_ns.to_string()
                        );
                        let page = capture
                            .page(0, 0, 10, &CanParser::new(), &cancelled)
                            .unwrap();
                        let times: Vec<f64> =
                            page.rows.iter().map(|r| r[0].parse().unwrap()).collect();
                        assert_eq!(times.len(), 3);
                        let expected = timeline.origin().timestamp_us(3_599_999_000) as f64 * 1e-6;
                        assert!((times[0] - expected).abs() < 1e-6);
                        assert!((times[2] - times[1] - 0.001).abs() < 1e-6);
                    }
                }
            }
        }
        if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
            let output = Command::new(python)
                .arg("tests/verify_timestamp_epochs.py")
                .args(&mf4_paths)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        for entry in std::fs::read_dir(&directory).unwrap() {
            std::fs::remove_file(entry.unwrap().path()).unwrap();
        }
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn native_mf4_round_trip() {
        let directory = std::env::temp_dir().join(format!("cyder mf4 {}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let dbc_path = directory.join("capture.dbc");
        let mut dbc = std::fs::read_to_string("tests/transmit.dbc").unwrap();
        dbc.push_str(concat!(
            "\nBO_ 291 Auxiliary: 3 Device\n",
            " SG_ voltage : 0|16@1+ (0.1,0) [0|6553.5] \"V\" PC\n",
            " SG_ temperature : 16|8@1- (0.5,-40) [-104|23.5] \"°C\" PC\n",
        ));
        std::fs::write(&dbc_path, dbc).unwrap();
        let mut parser = CanParser::new();
        parser.open_dbc(dbc_path.to_str().unwrap().into()).unwrap();
        let mut recorder =
            Recorder::start(&directory, 2, "mf4", parser, Origin::default()).unwrap();
        let filter = TraceFilter::parse("0:0,#FFFFFFFF").unwrap();
        for stamp in 0..6000 {
            let mut frame =
                CanFrame::new_eff(0x10302, &[0x6f, 0x12, 0x83, 0x3a, 11, 1, 0, 0]).unwrap();
            frame.set_timestamp(Some(10000 + stamp * 1000));
            recorder.record(&frame, "can0", Some(&filter)).unwrap();
            if stamp % 1000 == 0 {
                let mut auxiliary = CanFrame::new(0x123, &[123, 0, 246]).unwrap();
                auxiliary.set_timestamp(Some(10500 + stamp * 1000));
                recorder
                    .record(&auxiliary, "sensor °C", Some(&filter))
                    .unwrap();
            }
        }
        recorder.flush().unwrap();
        for (index, mut frame) in [
            CanFrame::new(0x123, &[0x12]).unwrap(),
            CanFrame::new(0x123, &[]).unwrap(),
            CanFrame::new_remote(0x124, 8, false).unwrap(),
            CanFrame::new_remote(0x1ABCDE, 3, true).unwrap(),
            CanFrame::new_error(4).unwrap(),
            CanFrame::new_eff(0x10302, &[0x6f, 0x12, 0x83, 0x3a]).unwrap(),
            CanFrame::new_eff(0x10302, &[0, 0, 0xc0, 0x7f, 11, 1, 0, 0]).unwrap(),
        ]
        .into_iter()
        .enumerate()
        {
            frame.set_timestamp(Some(7_000_000 + index as u64 * 1000));
            recorder.record(&frame, "can0", Some(&filter)).unwrap();
        }
        recorder
            .record(
                &CanFrame::new(0x456, &[0xFF]).unwrap(),
                "can0",
                Some(&TraceFilter::parse("123:7FF").unwrap()),
            )
            .unwrap();
        recorder.finish().unwrap();
        let cancelled = std::sync::atomic::AtomicBool::new(false);
        let mut dbc_decoder = CanParser::new();
        dbc_decoder
            .open_dbc(dbc_path.to_str().unwrap().into())
            .unwrap();
        let mut raw_capture = reader::Capture::open(&recorder.paths[0], &cancelled).unwrap();
        assert_eq!(
            raw_capture
                .info()
                .groups
                .iter()
                .map(|g| g.records)
                .sum::<u64>(),
            6013
        );
        let page = raw_capture.page(0, 0, 1, &dbc_decoder, &cancelled).unwrap();
        assert_eq!(page.rows[0][2], "10302");
        assert_eq!(page.rows[0][5], "6F 12 83 3A 0B 01 00 00");
        assert!(page.rows[0][6].contains("SetComplementaryFilter.odr = 11"));
        assert_eq!(
            raw_capture
                .page(1, 5, 500, &dbc_decoder, &cancelled)
                .unwrap()
                .rows[0][1],
            "sensor °C / bus 2"
        );
        let mut decoded_capture = reader::Capture::open(&recorder.paths[1], &cancelled).unwrap();
        assert_eq!(decoded_capture.info().groups[0].records, 6000);
        let page = decoded_capture
            .page(0, 5999, 500, &dbc_decoder, &cancelled)
            .unwrap();
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.rows[0][2], "11");
        assert!(
            decoded_capture.info().groups[1]
                .columns
                .contains(&"Auxiliary.temperature (°C)".into())
        );
        drop(raw_capture);
        drop(decoded_capture);
        if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
            let output = Command::new(python)
                .arg("tests/verify_mf4.py")
                .args(&recorder.paths)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        let paths = recorder.paths.clone();
        drop(recorder);
        for path in paths {
            std::fs::remove_file(path).unwrap();
        }
        for entry in std::fs::read_dir(&directory).unwrap() {
            std::fs::remove_file(entry.unwrap().path()).unwrap();
        }
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn csv_records_all_filtered_frames_and_keeps_decoded_separate() {
        let directory =
            std::env::temp_dir().join(format!("cyder recording {}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let mut parser = CanParser::new();
        parser.open_dbc("tests/transmit.dbc".into()).unwrap();
        let mut recorder =
            Recorder::start(&directory, 2, "csv", parser, Origin::default()).unwrap();
        let filter = TraceFilter::parse("00010302:DFFFFFFF").unwrap();
        for stamp in 0..250 {
            let mut frame =
                CanFrame::new_eff(0x10302, &[0x6f, 0x12, 0x83, 0x3a, 11, 1, 0, 0]).unwrap();
            frame.set_timestamp(Some(stamp));
            recorder.record(&frame, "can,\"0", Some(&filter)).unwrap();
            recorder
                .record(&CanFrame::new(0x123, &[0]).unwrap(), "can0", Some(&filter))
                .unwrap();
        }
        recorder
            .record(&CanFrame::new(0x100, &[0; 8]).unwrap(), "can0", None)
            .unwrap();
        recorder.finish().unwrap();
        let raw = std::fs::read_to_string(&recorder.paths[0]).unwrap();
        let decoded = std::fs::read_to_string(&recorder.paths[1]).unwrap();
        assert_eq!(raw.lines().count(), 252);
        assert_eq!(decoded.lines().count(), 752);
        assert!(raw.starts_with("\"Time\",\"Name\",\"Value\"\n"));
        assert!(decoded.starts_with("\"Time\",\"Name\",\"Value\"\n"));
        assert!(raw.contains("\"Raw Frame\",\"00010302#6F12833A0B010000\""));
        assert!(raw.contains("\"0.000001\",\"Raw Frame\""));
        assert!(decoded.contains("\"SetComplementaryFilter.odr\",\"11\""));
        assert!(decoded.contains("\"Raw Frame\",\"100#0000000000000000\""));
        assert!(!raw.contains("can0") && !raw.contains("can,"));
        assert!(decoded.contains("0.0010000000474974513"));
        let paths = recorder.paths.clone();
        drop(recorder);
        let log = paths[0].with_extension("events.csv");
        assert!(
            std::fs::read_to_string(&log)
                .unwrap()
                .contains("\"Direction\",\"Event\",\"Clock\"")
        );
        std::fs::remove_file(log).unwrap();
        for path in paths {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn validates_recording_options_and_quotes_csv() {
        assert!(
            Recorder::start(
                Path::new("."),
                1,
                "csv",
                CanParser::new(),
                Origin::default()
            )
            .is_err()
        );
        assert!(
            Recorder::start(
                Path::new("."),
                3,
                "csv",
                CanParser::new(),
                Origin::default()
            )
            .is_err()
        );
        let mut output = Vec::new();
        csv_row(&mut output, &["comma,value", "quote\"value", "new\nline"]).unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "\"comma,value\",\"quote\"\"value\",\"new\nline\"\n"
        );
    }

    #[test]
    fn decoded_records_have_a_consistent_signal_set() {
        let mut parser = CanParser::new();
        parser.open_dbc("tests/transmit.dbc".into()).unwrap();
        let valid = CanFrame::new_eff(0x10302, &[0x6f, 0x12, 0x83, 0x3a, 11, 1, 0, 0]).unwrap();
        assert_eq!(
            parser
                .decode_for_recording(&valid)
                .measurements
                .unwrap()
                .1
                .len(),
            3
        );
        let truncated = CanFrame::new_eff(0x10302, &[0x6f, 0x12, 0x83, 0x3a]).unwrap();
        assert!(
            parser
                .decode_for_recording(&truncated)
                .measurements
                .is_none()
        );
        let not_finite = CanFrame::new_eff(0x10302, &[0, 0, 0xc0, 0x7f, 11, 1, 0, 0]).unwrap();
        assert!(
            parser
                .decode_for_recording(&not_finite)
                .measurements
                .is_none()
        );
        assert!(
            parser
                .decode_for_recording(&CanFrame::new_remote(0x10302, 8, true).unwrap())
                .measurements
                .is_none()
        );
    }

    #[test]
    fn raw_decoded_and_empty_mf4_modes_finalize() {
        let directory = std::env::temp_dir().join(format!("cyder modes {}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        for format in ["csv", "mf4"] {
            for mode in 0..=2 {
                let mut parser = CanParser::new();
                if mode != 0 {
                    parser.open_dbc("tests/transmit.dbc".into()).unwrap();
                }
                let mut recorder =
                    Recorder::start(&directory, mode, format, parser, Origin::default()).unwrap();
                assert_eq!(recorder.paths.len(), if mode == 2 { 2 } else { 1 });
                recorder.finish().unwrap();
                for path in &recorder.paths {
                    let bytes = std::fs::read(path).unwrap();
                    assert!(bytes.starts_with(if format == "mf4" {
                        b"MDF     "
                    } else {
                        b"\"Time\",\"Name\",\"Value\""
                    }));
                }
            }
        }
        for entry in std::fs::read_dir(&directory).unwrap() {
            std::fs::remove_file(entry.unwrap().path()).unwrap();
        }
        std::fs::remove_dir(directory).unwrap();
    }
}
