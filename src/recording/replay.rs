//! Read-only event navigation. File coordinates are group and original
//! record number, even when several signals share one displayed timestamp.
use super::{
    mf4::Mf4Writer,
    offline::Selection,
    reader::{Capture, CaptureRow},
};
use crate::{
    can_parser::CanParser,
    incident::Info,
    lanes::{Lane, Point},
};
use std::{
    collections::BTreeMap,
    fs::File,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_RECORDS: usize = 2_000_000;
const MAX_SAMPLES: usize = 4_000_000;

#[derive(Clone, Copy)]
pub(super) struct Position {
    pub ns: i128,
    pub us: i64,
    pub group: usize,
    pub index: u64,
    pub first: u64,
    pub rows: u64,
}

#[derive(Default)]
pub(super) struct Replay {
    pub events: Vec<Position>,
    pub lanes: Vec<Lane>,
}

impl Selection {
    pub(super) fn probe(
        &self,
        capture: &mut Capture,
        parser: &CanParser,
        cancel: &AtomicBool,
        position: Position,
    ) -> Result<crate::probe::Input, String> {
        let row = capture.row(position.group, position.index, parser)?;
        let frame = row
            .frame
            .as_ref()
            .ok_or("Choose a raw CAN event to inspect bits.")?;
        let bus = if let Some(bus) = row.bus {
            format!("{} · bus {bus}", row.interface)
        } else {
            row.interface.clone()
        };
        let mut input = crate::probe::Input::new(frame, bus)?;
        self.visit(capture, parser, cancel, |pos, r| {
            if r.interface == row.interface
                && r.bus == row.bus
                && let Some(f) = r.frame
                && input.accepts(&f)
            {
                if input.samples.len() >= 100_000 {
                    return Err("Filter to at most 100,000 matching frames for raw preview.".into());
                }
                input.samples.push_back((pos.us, f.data().to_vec()));
            }
            Ok(())
        })?;
        Ok(input)
    }
    pub(super) fn visit(
        &self,
        capture: &mut Capture,
        parser: &CanParser,
        cancel: &AtomicBool,
        mut f: impl FnMut(Position, CaptureRow) -> Result<(), String>,
    ) -> Result<(), String> {
        for group in 0..capture.info().groups.len() {
            let selected = self.indices.as_ref().map(|groups| &groups[group]);
            let count = selected.map_or(capture.info().groups[group].records, |v| v.len() as u64);
            let mut first = 0;
            for i in 0..count {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Timeline operation cancelled.".into());
                }
                let index = selected.map_or(i, |v| v[i as usize].0);
                let row = capture.row(group, index, parser)?;
                let rows = row.signal_rows.len() as u64;
                let ns = row
                    .signal_rows
                    .first()
                    .and_then(|r| super::candump::nanos(&r[0]))
                    .ok_or_else(|| {
                        format!("Missing or out-of-range time in group {group}, record {index}.")
                    })?
                    - capture.time_origin();
                let us = i64::try_from((ns + ns.signum() * 500) / 1000)
                    .map_err(|_| "Timestamp outside timeline range.")?;
                f(
                    Position {
                        ns,
                        us,
                        group,
                        index,
                        first,
                        rows,
                    },
                    row,
                )?;
                first += rows;
            }
        }
        Ok(())
    }
    pub(super) fn replay(
        &self,
        capture: &mut Capture,
        parser: &CanParser,
        info: Option<&Info>,
        cancel: &AtomicBool,
    ) -> Result<Replay, String> {
        let mut view = Replay::default();
        let mut by_name = BTreeMap::new();
        let mut samples = 0;
        self.visit(capture,parser,cancel,|pos,row|{
            if view.events.len()>=MAX_RECORDS || samples+row.samples.len()>MAX_SAMPLES{
                return Err("Timeline exceeds 2 million events or 4 million samples. Narrow the filter or use paged browsing.".into());
            }
            let n=view.events.len();
            view.events.push(pos);
            for s in row.samples{
                samples+=1;
                let key=(pos.group,row.interface.clone(),row.bus,s.name.clone());
                if !by_name.contains_key(&key) && by_name.len()>=4096{return Err("Choose fewer than 4096 signal lanes.".into());}
                let index=*by_name.entry(key).or_insert_with(||{
                    view.lanes.push(Lane{name:format!("{} {}",row.interface,s.name),unit:s.unit,..Default::default()});
                    view.lanes.len()-1
                });
                let lane=&mut view.lanes[index];
                if s.value.is_finite(){
                    lane.points.push(Point{us:pos.us,value:s.value,source:Some(n as u64)});
                }else{lane.gaps.push(pos.us);}
            }
            Ok(())
        })?;
        if view.events.is_empty() {
            return Err("No samples in this selection.".into());
        }
        let mut indices = (0..view.events.len()).collect::<Vec<_>>();
        indices.sort_by_key(|&n| view.events[n].ns);
        let mut sorted = Vec::with_capacity(indices.len());
        let mut remap = vec![0; indices.len()];
        for (index, n) in indices.into_iter().enumerate() {
            sorted.push(view.events[n]);
            remap[n] = index;
        }
        view.events = sorted;
        for lane in &mut view.lanes {
            for p in &mut lane.points {
                p.source = p.source.map(|n| remap[n as usize] as u64);
            }
            if let Some(log) = info {
                lane.gaps.extend(log.gaps.iter().map(|m| m.time_us as i64));
            }
            lane.finish();
        }
        Ok(view)
    }

    pub(super) fn slice(
        &self,
        capture: &mut Capture,
        parser: &CanParser,
        source: &Path,
        path: &Path,
        range: (i64, i64),
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        if range.1 < range.0
            || path
                .extension()
                .is_none_or(|s| !s.eq_ignore_ascii_case("mf4"))
        {
            return Err("Choose a valid time interval and a new .mf4 file.".into());
        }
        let epoch = capture
            .info()
            .start_time_ns
            .parse::<u64>()
            .map_err(|e| e.to_string())?;
        let groups = capture.info().groups.clone();
        let notes = path.with_extension("trigger.json");
        let mut info = Info::read(source).unwrap_or_else(|| Info {
            interface: "Selection".into(),
            epoch_ns: epoch,
            start_us: 0,
            end_us: 0,
            frames: 0,
            markers: Vec::new(),
            gaps: Vec::new(),
            complete: true,
            reduced_history: false,
            short_post: false,
            omitted_notes: 0,
        });
        info.start_us = range.0.into();
        info.end_us = range.1.into();
        info.frames = 0;
        info.markers.extend_from_slice(&self.markers);
        info.markers.sort_by_key(|m| m.time_us);
        for notes in [&mut info.markers, &mut info.gaps] {
            notes.retain(|m| (info.start_us..=info.end_us).contains(&m.time_us));
        }
        let output =
            File::create_new(path).map_err(|e| format!("Choose a new MF4 destination: {e}"))?;
        let mut created_notes = false;
        let result = (|| {
            let mut writer = Mf4Writer::start(Some(output), None, epoch, 0)?;
            self.visit(capture, parser, cancel, |pos, row| {
                if (range.0..=range.1).contains(&pos.us) {
                    writer.copy_row(pos.group, &groups[pos.group], &row, pos.us)?;
                    info.frames += 1;
                }
                Ok(())
            })?;
            if info.frames == 0 {
                return Err("No events between these cursors.".to_string());
            }
            writer.finish()?;
            let log = File::create_new(&notes).map_err(|e| e.to_string())?;
            created_notes = true;
            serde_json::to_writer_pretty(log, &info).map_err(|e| e.to_string())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(path);
            if created_notes {
                let _ = std::fs::remove_file(notes);
            }
        }
        result
    }
}

impl Replay {
    pub fn range(&self) -> (i64, i64) {
        (self.events[0].us, self.events.last().unwrap().us)
    }
    pub fn seek(&self, t: i64) -> usize {
        self.events
            .partition_point(|e| e.us < t)
            .min(self.events.len() - 1)
    }
    pub fn row(&self, group: usize, row: u64) -> Option<usize> {
        self.events
            .iter()
            .position(|e| e.group == group && (e.first..e.first + e.rows).contains(&row))
    }
}
