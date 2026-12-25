//! Only matching frames consume display capacity. Sequence numbers never reset,
//! including across filter changes, disconnection and display clears.
use crate::{engine::Id, frame::CanFrame};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

pub const DEFAULT_LIMIT: usize = 8192;
pub const MAX_LIMIT: usize = 100_000;

#[derive(Hash, PartialEq, Eq, Clone)]
struct Key(Arc<str>, Id, bool, bool, bool, crate::provenance::Event);

#[derive(Clone, Debug)]
pub struct Entry {
    pub number: u64,
    pub bus: Arc<str>,
    pub frame: CanFrame,
    pub changed: u64,
}

impl Entry {
    fn key(&self) -> Key {
        Key(
            self.bus.clone(),
            Id::of(self),
            self.is_rtr(),
            self.is_error(),
            self.fd_flags.is_some(),
            self.meta.event,
        )
    }
}

impl std::ops::Deref for Entry {
    type Target = CanFrame;
    fn deref(&self) -> &CanFrame {
        &self.frame
    }
}

pub type Rows = VecDeque<Arc<Entry>>;

pub struct History {
    rows: Rows,
    last: HashMap<Key, Arc<Entry>>,
    bus: Arc<str>,
    next: u64,
    limit: usize,
}

impl Default for History {
    fn default() -> Self {
        Self {
            rows: Rows::new(),
            last: HashMap::new(),
            bus: Arc::from(""),
            next: 1,
            limit: DEFAULT_LIMIT,
        }
    }
}

impl std::ops::Deref for History {
    type Target = Rows;
    fn deref(&self) -> &Rows {
        &self.rows
    }
}

impl History {
    pub fn push(&mut self, bus: &str, frame: CanFrame) {
        if &*self.bus != bus {
            self.bus = Arc::from(bus);
        }
        let mut entry = Entry {
            number: self.next,
            bus: self.bus.clone(),
            frame,
            changed: 0,
        };
        self.next += 1;
        let key = entry.key();
        if let Some(prev) = self.last.get(&key) {
            for (i, byte) in entry.frame.data().iter().enumerate() {
                if prev.data().get(i) != Some(byte) {
                    entry.changed |= 1 << i;
                }
            }
        }
        let entry = Arc::new(entry);
        self.last.insert(key, entry.clone());
        self.rows.push_back(entry);
        self.trim(self.limit);
    }

    pub fn trim(&mut self, limit: usize) {
        self.limit = limit.clamp(1, MAX_LIMIT);
        while self.rows.len() > self.limit {
            let first = self.rows.pop_front().unwrap();
            let key = first.key();
            if self
                .last
                .get(&key)
                .is_some_and(|e| e.number == first.number)
            {
                self.last.remove(&key);
            }
        }
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&Entry) -> bool) {
        self.rows.retain(|e| keep(e));
        self.last.clear();
        for e in &self.rows {
            self.last.insert(e.key(), e.clone());
        }
    }
    pub fn clear(&mut self) {
        self.rows.clear();
        self.last.clear();
    }

    // The UI may lag by many frames. Drop expired entries and copy just the
    // new references, keeping decoding and formatting outside the RX lock.
    pub fn sync(&self, out: &mut Rows) {
        let Some(first) = self.rows.front() else {
            out.clear();
            return;
        };
        while out.front().is_some_and(|e| e.number < first.number) {
            out.pop_front();
        }
        let from = out.back().map_or(0, |last| {
            self.rows.partition_point(|e| e.number <= last.number)
        });
        out.extend(self.rows.range(from..).cloned());
    }
}

#[test]
fn changed_bytes_are_scoped_and_previous_id_storage_is_bounded() {
    let mut h = History::default();
    h.trim(8);
    h.push("can0", CanFrame::new(1, &[1, 2]).unwrap());
    h.push("can1", CanFrame::new(1, &[1, 3]).unwrap());
    h.push("can0", CanFrame::new_eff(1, &[1, 4]).unwrap());
    h.push("can0", CanFrame::new_error(1).unwrap());
    h.push("can0", CanFrame::new_remote(1, 2, false).unwrap());
    h.push("can0", CanFrame::new(2, &[1, 5]).unwrap());
    assert!(h.iter().all(|e| e.changed == 0));
    h.push("can0", CanFrame::new(1, &[1, 7]).unwrap());
    assert_eq!(h.back().unwrap().changed, 2);
    for id in 100..50_000 {
        h.push("can0", CanFrame::new_eff(id, &[]).unwrap());
    }
    assert_eq!(h.last.len(), 8);
    assert_eq!(h.len(), 8);
}
