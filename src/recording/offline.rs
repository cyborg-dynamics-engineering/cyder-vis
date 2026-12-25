//! Shared selection and streaming CSV conversion for the offline viewer.
use super::reader::{Capture, CaptureInfo, Page};
use crate::{can_parser::CanParser, trace_filter::TraceFilter};
use std::{
    collections::{BTreeMap, HashSet},
    fs::OpenOptions,
    io::{BufWriter, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, String>;

pub(super) struct FilterSpec {
    pub candump: String,
    pub messages: Option<HashSet<String>>,
    pub non_decoded: bool,
}

impl Default for FilterSpec {
    fn default() -> Self {
        Self {
            candump: String::new(),
            messages: None,
            non_decoded: true,
        }
    }
}

#[derive(Default)]
pub(super) struct Selection {
    pub markers: Vec<crate::incident::Marker>,
    pub structured: bool,
    pub range: Option<(i64, i64)>,
    // Original record index and cumulative displayed rows. One frame can expand
    // into many signals, including across the boundary between two pages.
    pub(super) indices: Option<Vec<Vec<(u64, u64)>>>,
    pub messages: BTreeMap<String, u64>,
    pub non_decoded: u64,
}

impl Selection {
    pub fn build(
        capture: &mut Capture,
        parser: &CanParser,
        spec: &FilterSpec,
        cancelled: &AtomicBool,
    ) -> Result<Self> {
        let decoded = parser.dbc().is_some();
        let candump = TraceFilter::parse(&spec.candump)?;
        let active = if decoded {
            spec.messages.is_some() || !spec.non_decoded
        } else {
            !spec.candump.trim().is_empty()
        };
        let mut selection = Self::default();
        if !active && !decoded {
            return Ok(selection);
        }
        let counts: Vec<_> = capture
            .info()
            .groups
            .iter()
            .map(|group| group.records)
            .collect();
        let mut indices = vec![Vec::new(); counts.len()];
        let mut indexed = 0usize;
        for (group, count) in counts.into_iter().enumerate() {
            for index in 0..count {
                check(cancelled)?;
                let row = capture.row(group, index, parser)?;
                if let Some(message) = &row.message {
                    *selection.messages.entry(message.clone()).or_default() += 1;
                } else if capture.info().groups[group].kind == "can" {
                    selection.non_decoded += 1;
                }
                let keep = if capture.info().groups[group].kind != "can" {
                    true
                } else if decoded {
                    row.message.as_ref().map_or(spec.non_decoded, |name| {
                        spec.messages
                            .as_ref()
                            .is_none_or(|messages| messages.contains(name))
                    })
                } else {
                    row.frame
                        .as_ref()
                        .is_some_and(|frame| candump.matches(frame, &row.interface))
                };
                if keep && !row.signal_rows.is_empty() {
                    indexed += 1;
                    if indexed > 16_000_000 {
                        return Err(
                            "Filtered capture exceeds the 16 million row browsing limit.".into(),
                        );
                    }
                    let indices = &mut indices[group];
                    let end = indices
                        .last()
                        .map_or(0u64, |(_, end)| *end)
                        .checked_add(row.signal_rows.len() as u64)
                        .ok_or("Too many decoded rows.")?;
                    indices.push((index, end));
                }
            }
        }
        selection.indices = Some(indices);
        Ok(selection)
    }

    pub fn info(&self, capture: &Capture) -> CaptureInfo {
        let mut info = capture.info().clone();
        if let Some(indices) = &self.indices {
            for (group, rows) in info.groups.iter_mut().zip(indices) {
                group.records = rows.last().map_or(0, |(_, end)| *end);
            }
        } else {
            for group in &mut info.groups {
                if group.kind == "signals" {
                    group.records = group
                        .records
                        .saturating_mul(group.columns.len().saturating_sub(1) as u64);
                }
            }
        }
        for group in &mut info.groups {
            group.columns = ["Time", "Name", "Value"].map(str::to_string).to_vec();
        }
        info
    }

    pub fn page(
        &self,
        capture: &mut Capture,
        group: usize,
        offset: u64,
        limit: usize,
        parser: &CanParser,
        cancelled: &AtomicBool,
    ) -> Result<Page> {
        let info = self.info(capture);
        let total = info
            .groups
            .get(group)
            .ok_or("Unknown MDF channel group.")?
            .records;
        let offset = offset.min(total);
        let mut rows = Vec::new();
        let mut notes = Vec::new();
        let limit = limit.min(500);
        let (first, mut skip) = if let Some(indices) = &self.indices {
            let first = indices[group].partition_point(|(_, end)| *end <= offset);
            (
                first as u64,
                offset
                    - if first == 0 {
                        0
                    } else {
                        indices[group][first - 1].1
                    },
            )
        } else {
            let width = if capture.info().groups[group].kind == "signals" {
                capture.info().groups[group].columns.len().saturating_sub(1) as u64
            } else {
                1
            };
            if width == 0 {
                return Ok(Page {
                    notes,
                    group,
                    offset,
                    total,
                    rows,
                });
            }
            (offset / width, offset % width)
        };
        let records = self
            .indices
            .as_ref()
            .map_or(capture.info().groups[group].records, |indices| {
                indices[group].len() as u64
            });
        for selected in first..records {
            check(cancelled)?;
            let original = self
                .indices
                .as_ref()
                .map_or(selected, |indices| indices[group][selected as usize].0);
            let row = capture.row(group, original, parser)?;
            let note = format!(
                "{} · bus {} · {} · {}",
                row.interface,
                row.bus
                    .map_or_else(|| "unknown".to_owned(), |n| n.to_string()),
                row.meta.label(),
                row.raw
            );
            rows.extend(
                row.signal_rows
                    .into_iter()
                    .skip(skip as usize)
                    .take(limit - rows.len()),
            );
            notes.resize(rows.len(), note);
            skip = 0;
            if rows.len() == limit {
                break;
            }
        }
        Ok(Page {
            notes,
            group,
            offset,
            total,
            rows,
        })
    }

    /// Export the same three-column signal view used by paged browsing.
    pub fn csv(
        &self,
        capture: &mut Capture,
        parser: &CanParser,
        output: &mut impl Write,
        cancelled: &AtomicBool,
    ) -> Result<u64> {
        if self.structured {
            return self.structured_csv(capture, parser, output, cancelled);
        }
        super::csv_row(output, &["Time", "Name", "Value"]).map_err(|e| e.to_string())?;
        let mut count = 0;
        self.visit(capture, parser, cancelled, |pos, row| {
            if self.range.is_none_or(|(a, b)| (a..=b).contains(&pos.us)) {
                for fields in row.signal_rows {
                    super::csv_row(output, &[&fields[0], &fields[1], &fields[2]])
                        .map_err(|e| format!("Cannot write CSV: {e}"))?;
                    count += 1;
                }
            }
            Ok(())
        })?;
        Ok(count)
    }

    fn structured_csv(
        &self,
        capture: &mut Capture,
        parser: &CanParser,
        output: &mut impl Write,
        cancelled: &AtomicBool,
    ) -> Result<u64> {
        // Sort positions, never expanded signals or payloads. The two source
        // coordinates also give identical timestamps a deterministic order.
        let mut positions = Vec::new();
        self.visit(capture, parser, cancelled, |pos, _| {
            if self.range.is_none_or(|(a, b)| (a..=b).contains(&pos.us)) {
                if positions.len() >= 16_000_000 {
                    return Err("Select fewer than 16 million events for structured CSV.".into());
                }
                positions.push((pos.ns, pos.group, pos.index));
            }
            Ok(())
        })?;
        positions.sort_unstable();
        super::csv_row(
            output,
            &[
                "Time",
                "Interface",
                "BusChannel",
                "Direction",
                "Event",
                "Clock",
                "Change",
                "ID",
                "Format",
                "RTR",
                "Error",
                "FD",
                "BRS",
                "ESI",
                "DLC",
                "Length",
                "Data",
                "Signal",
                "Value",
                "Unit",
                "Note",
                "Group",
                "Record",
                "StartTimeNs",
                "NominalBitrate",
                "DataBitrate",
            ],
        )
        .map_err(|e| e.to_string())?;
        let mut count = 0;
        for (_, group, index) in positions {
            check(cancelled)?;
            let row = capture.row(group, index, parser)?;
            let meta = row.meta;
            let mut wire: [String; 10] = Default::default();
            if let Some(f) = &row.frame {
                let data = if f.is_rtr() { &[][..] } else { f.data() };
                let flags = f.fd_flags.unwrap_or(0);
                wire = [
                    format!("{:X}", f.id()),
                    if f.is_extended() {
                        "extended"
                    } else {
                        "standard"
                    }
                    .into(),
                    f.is_rtr().to_string(),
                    f.is_error().to_string(),
                    f.fd_flags.is_some().to_string(),
                    (flags & 1 != 0).to_string(),
                    (flags & 2 != 0).to_string(),
                    f.dlc().to_string(),
                    data.len().to_string(),
                    data.iter().map(|b| format!("{b:02X}")).collect(),
                ];
            }
            let bus = row.bus.map_or_else(|| "unknown".into(), |n| n.to_string());
            for (i, fields) in row.signal_rows.iter().enumerate() {
                let mut columns = vec![
                    fields[0].as_str(),
                    &row.interface,
                    &bus,
                    meta.event.direction(),
                    meta.event.text(),
                    meta.source.text(),
                    meta.change.text(),
                ];
                columns.extend(wire.iter().map(String::as_str));
                let (name, value, unit, note) = match row.samples.get(i) {
                    Some(s) if s.value.is_finite() => {
                        (s.name.as_str(), s.number(), s.unit.as_str(), "")
                    }
                    Some(s) => (
                        s.name.as_str(),
                        String::new(),
                        s.unit.as_str(),
                        fields[2].as_str(),
                    ),
                    None => (
                        "",
                        String::new(),
                        "",
                        if fields[1] == "Raw Frame" {
                            ""
                        } else {
                            fields[2].as_str()
                        },
                    ),
                };
                let g = group.to_string();
                let r = index.to_string();
                let rates = row.frame.as_ref().and_then(|f| f.rates);
                let nominal = rates.map_or_else(String::new, |r| r.nominal.to_string());
                let data = rates.map_or_else(String::new, |r| r.data.to_string());
                columns.extend([
                    name,
                    &value,
                    unit,
                    note,
                    &g,
                    &r,
                    &capture.info().start_time_ns,
                    &nominal,
                    &data,
                ]);
                super::csv_row(output, &columns).map_err(|e| format!("Cannot write CSV: {e}"))?;
                count += 1;
            }
        }
        Ok(count)
    }

    pub fn estimate(
        &self,
        capture: &mut Capture,
        parser: &CanParser,
        cancelled: &AtomicBool,
    ) -> Result<ExportSize> {
        let mut counter = Counter(0);
        let rows = self.csv(capture, parser, &mut counter, cancelled)?;
        Ok(ExportSize {
            bytes: counter.0,
            rows,
        })
    }

    pub fn export(
        &self,
        capture: &mut Capture,
        parser: &CanParser,
        source: &Path,
        destination: &Path,
        cancelled: &AtomicBool,
    ) -> Result<ExportSize> {
        if destination
            .canonicalize()
            .ok()
            .zip(source.canonicalize().ok())
            .is_some_and(|(a, b)| a == b)
        {
            return Err("The CSV destination must differ from the source capture.".into());
        }
        if destination
            .extension()
            .is_none_or(|extension| !extension.eq_ignore_ascii_case("csv"))
        {
            return Err("Choose a destination with the .csv extension.".into());
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temporary =
            destination.with_file_name(format!(".cyder-csv-{}-{stamp}.tmp", std::process::id()));
        let result = (|| {
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .map_err(|e| format!("Cannot create CSV: {e}"))?;
            let mut output = BufWriter::new(file);
            let rows = self.csv(capture, parser, &mut output, cancelled)?;
            output
                .flush()
                .map_err(|e| format!("Cannot flush CSV: {e}"))?;
            output
                .get_ref()
                .sync_all()
                .map_err(|e| format!("Cannot finish CSV: {e}"))?;
            let bytes = output
                .get_ref()
                .metadata()
                .map_err(|e| e.to_string())?
                .len();
            drop(output);
            check(cancelled)?;
            std::fs::rename(&temporary, destination)
                .map_err(|e| format!("Cannot save CSV: {e}"))?;
            Ok(ExportSize { bytes, rows })
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(temporary);
        }
        result
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ExportSize {
    pub bytes: u64,
    pub rows: u64,
}
struct Counter(u64);
impl Write for Counter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len() as u64;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn check(cancelled: &AtomicBool) -> Result<()> {
    if cancelled.load(Ordering::Relaxed) {
        Err("MF4 operation cancelled.".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_preserves_existing_output_and_removes_partial_file() {
        let cancelled = AtomicBool::new(false);
        let source = Path::new("tests/mf4/raw.mf4");
        let mut capture = Capture::open(source, &cancelled).unwrap();
        let parser = CanParser::new();
        let selection = Selection::default();
        let directory =
            std::env::temp_dir().join(format!("cyder-cancel-export-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let destination = directory.join("existing.csv");
        std::fs::write(&destination, "previous export").unwrap();
        cancelled.store(true, Ordering::Relaxed);
        assert!(
            selection
                .export(&mut capture, &parser, source, &destination, &cancelled)
                .unwrap_err()
                .contains("cancelled")
        );
        assert_eq!(
            std::fs::read_to_string(&destination).unwrap(),
            "previous export"
        );
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
        std::fs::remove_file(destination).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }
}
