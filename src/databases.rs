//! A staged mapping uses logical buses. No adapter name is saved here.
use crate::can_parser::CanParser;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Default, Clone, PartialEq, Debug)]
pub struct Draft {
    pub files: Vec<(u8, PathBuf)>,
    pub choices: BTreeMap<(u8, u32), Option<usize>>,
    pub active: u8,
}
pub struct Stage {
    pub draft: Draft,
    files: Vec<CanParser>,
    pub conflicts: BTreeMap<(u8, u32), Vec<(usize, String)>>,
}
#[derive(Default, Clone)]
pub struct Map {
    pub draft: Draft,
    pub files: Vec<CanParser>,
    pub buses: BTreeMap<u8, CanParser>,
}

impl Draft {
    pub fn single(path: Option<PathBuf>) -> Self {
        Self {
            files: path.into_iter().map(|p| (1, p)).collect(),
            active: 1,
            ..Default::default()
        }
    }
    pub fn stage(&self) -> Result<Stage, String> {
        if self.files.len() > 64 || !(1..=2).contains(&self.active) {
            return Err("Choose bus 1 or 2 and up to 64 databases.".into());
        }
        let mut files = Vec::new();
        let mut conflicts = BTreeMap::<_, Vec<_>>::new();
        for (i, (bus, path)) in self.files.iter().enumerate() {
            if !(1..=2).contains(bus) {
                return Err("Invalid logical bus assignment.".into());
            }
            let mut parser = CanParser::new();
            parser
                .open_dbc(path.to_string_lossy().into_owned())
                .map_err(|e| format!("{}\n{e}", path.display()))?;
            for m in &parser.dbc().unwrap().messages {
                let signals = m
                    .signals
                    .iter()
                    .map(|s| {
                        format!(
                            "{} @{}|{} ×{} {:+} {}",
                            s.name, s.start_bit, s.size, s.factor, s.offset, s.unit
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                conflicts.entry((*bus, m.id.raw())).or_default().push((
                    i,
                    format!(
                        "{} · {} ({} bytes) · {signals}",
                        path.display(),
                        m.name,
                        m.size
                    ),
                ));
            }
            files.push(parser);
        }
        conflicts.retain(|_, values| values.len() > 1);
        let mut draft = self.clone();
        draft.choices.retain(|key, selected| {
            conflicts
                .get(key)
                .is_some_and(|opts| selected.is_none_or(|n| opts.iter().any(|(i, _)| *i == n)))
        });
        Ok(Stage {
            draft,
            files,
            conflicts,
        })
    }
}
impl Stage {
    pub fn finish(self) -> Result<Map, String> {
        for (&(bus, raw), options) in &self.conflicts {
            if !self.draft.choices.contains_key(&(bus, raw)) {
                return Err(format!(
                    "Bus {bus} {} conflict. Choose a source or raw only.\n{}",
                    label(raw),
                    options
                        .iter()
                        .map(|(_, name)| name.clone())
                        .collect::<Vec<_>>()
                        .join("\n")
                ));
            }
        }
        let mut buses = BTreeMap::new();
        for bus in 1..=2 {
            let inputs = self
                .draft
                .files
                .iter()
                .enumerate()
                .filter(|(_, f)| f.0 == bus)
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            let Some(&first) = inputs.first() else {
                continue;
            };
            if inputs.len() == 1 {
                buses.insert(bus, self.files[first].clone());
                continue;
            }
            let mut merged = self.files[first].dbc().unwrap().clone();
            merged.messages.clear();
            merged.attribute_values_message.clear();
            merged.signal_extended_value_type_list.clear();
            merged.extended_multiplex.clear();
            let mut hash = Sha256::new();
            for i in inputs {
                let p = &self.files[i];
                let dbc = p.dbc().unwrap();
                let keep = |id: u32| {
                    self.draft
                        .choices
                        .get(&(bus, id))
                        .is_none_or(|s| *s == Some(i))
                };
                hash.update(&p.digest);
                for m in dbc.messages.iter().filter(|m| keep(m.id.raw())) {
                    hash.update(m.id.raw().to_le_bytes());
                    merged.messages.push(m.clone());
                }
                merged.attribute_values_message.extend(
                    dbc.attribute_values_message
                        .iter()
                        .filter(|a| keep(a.message_id.raw()))
                        .cloned(),
                );
                merged.signal_extended_value_type_list.extend(
                    dbc.signal_extended_value_type_list
                        .iter()
                        .filter(|a| keep(a.message_id.raw()))
                        .cloned(),
                );
                merged.extended_multiplex.extend(
                    dbc.extended_multiplex
                        .iter()
                        .filter(|a| keep(a.message_id.raw()))
                        .cloned(),
                );
            }
            buses.insert(
                bus,
                CanParser::from_database(
                    merged,
                    hash.finalize()
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect(),
                )
                .map_err(|e| e.to_string())?,
            );
        }
        Ok(Map {
            draft: self.draft,
            files: self.files,
            buses,
        })
    }
}
impl Map {
    pub fn parser(&self) -> CanParser {
        self.buses
            .get(&self.draft.active)
            .cloned()
            .unwrap_or_default()
    }
    pub fn path(&self) -> Option<PathBuf> {
        self.draft
            .files
            .iter()
            .find(|(b, _)| *b == self.draft.active)
            .map(|(_, p)| p.clone())
    }
}
pub fn label(raw: u32) -> String {
    if raw >> 31 == 1 {
        format!("extended {:08X}", raw & 0x1fff_ffff)
    } else {
        format!("standard {raw:03X}")
    }
}
