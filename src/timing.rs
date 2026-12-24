//! Arrival deadlines use the process monotonic clock. Frame timestamps only
//! measure periods, so USB buffering or a clock reset cannot move a deadline.
use crate::{can_parser::CanParser, engine::Id, frame::CanFrame, health::Health};
use can_dbc::AttributeValue;
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rule {
    pub period_ms: u64,
    pub timeout_ms: u64,
    pub grace_ms: u64,
}

impl Rule {
    pub fn validate(self) -> Result<Self, String> {
        if self.period_ms == 0
            || self.timeout_ms < self.period_ms
            || self.timeout_ms > 86_400_000
            || self.grace_ms > 86_400_000
        {
            Err("Set a positive period, a timeout at least as long, and a timeout and grace of at most one day.".into())
        } else {
            Ok(self)
        }
    }
}

fn dbc_rules(parser: &CanParser) -> BTreeMap<Id, Rule> {
    let mut rules = BTreeMap::new();
    let Some(dbc) = parser.dbc() else {
        return rules;
    };
    for attribute in &dbc.attribute_values_message {
        if attribute.name != "GenMsgCycleTime" {
            continue;
        }
        let period_ms = match attribute.value {
            AttributeValue::Uint(n) => n,
            AttributeValue::Int(n) if n > 0 => n as u64,
            AttributeValue::Double(n) if n.is_finite() && n.fract() == 0. => n as u64,
            _ => continue,
        };
        if period_ms == 0 {
            continue;
        }
        let timeout_ms = period_ms.saturating_mul(3);
        let raw = attribute.message_id.raw();
        let id = Id(raw & 0x1fff_ffff, raw & 0x8000_0000 != 0);
        rules.insert(
            id,
            Rule {
                period_ms,
                timeout_ms,
                grace_ms: timeout_ms,
            },
        );
    }
    rules
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Disconnected,
    Gap,
    Event,
    Starting,
    Never,
    Current,
    Late,
    Missing,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Gap => "Coverage gap",
            Self::Event => "Event-driven",
            Self::Starting => "Waiting",
            Self::Never => "Never seen",
            Self::Current => "Current",
            Self::Late => "Late",
            Self::Missing => "Missing",
        }
    }
    pub fn stale(self) -> bool {
        matches!(
            self,
            Self::Missing | Self::Never | Self::Gap | Self::Disconnected | Self::Starting
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub fd_count: u64,
    pub rule: Option<Rule>,
    pub count: u64,
    pub last: Option<u64>,
    pub min: u64,
    pub max: u64,
    pub mean: f64,
    pub intervals: u64,
    variance_sum: f64,
    stamp: Option<u64>,
    since: u64,
    outage: bool,
    gap: bool,
}

impl Stats {
    pub fn jitter(&self) -> f64 {
        (self.variance_sum / self.intervals.max(1) as f64)
            .max(0.)
            .sqrt()
    }
    pub fn age(&self, now: u64) -> u64 {
        now.saturating_sub(self.last.unwrap_or(self.since))
    }
    fn status(&self, now: u64, connected: bool) -> Status {
        if !connected {
            return Status::Disconnected;
        }
        if self.gap {
            return Status::Gap;
        }
        let Some(rule) = self.rule else {
            return Status::Event;
        };
        let age = self.age(now);
        if self.last.is_none() {
            if age >= rule.grace_ms.saturating_mul(1000) {
                Status::Never
            } else {
                Status::Starting
            }
        } else if age >= rule.timeout_ms.saturating_mul(1000) {
            Status::Missing
        } else if age > rule.period_ms.saturating_mul(1000) {
            Status::Late
        } else {
            Status::Current
        }
    }
    fn check(&mut self, now: u64) -> Option<u64> {
        if !self.outage && matches!(self.status(now, true), Status::Never | Status::Missing) {
            self.outage = true;
            let rule = self.rule?;
            let delay = if self.last.is_some() {
                rule.timeout_ms
            } else {
                rule.grace_ms
            };
            return Some(
                self.last
                    .unwrap_or(self.since)
                    .saturating_add(delay.saturating_mul(1000)),
            );
        }
        None
    }
    fn observe(&mut self, now: u64, stamp: u64) -> bool {
        self.count += 1;
        if let Some(previous) = self.stamp {
            // Count a delayed packet without rewinding the measurement clock
            // or treating an older sample as recovery from an outage.
            let Some(delta) = stamp.checked_sub(previous) else {
                return false;
            };
            self.intervals += 1;
            self.min = if self.intervals == 1 {
                delta
            } else {
                self.min.min(delta)
            };
            self.max = self.max.max(delta);
            let diff = delta as f64 - self.mean;
            self.mean += diff / self.intervals as f64;
            self.variance_sum += diff * (delta as f64 - self.mean);
        }
        self.stamp = Some(stamp);
        self.last = Some(now);
        self.gap = false;
        std::mem::take(&mut self.outage)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Timeout,
    Recovery,
}

#[derive(Debug, Clone, Copy)]
pub struct Event {
    pub at: u64,
    pub id: Id,
    pub change: Change,
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub now: u64,
    pub connected: bool,
    pub rows: BTreeMap<Id, Stats>,
    pub events: VecDeque<Event>,
    pub event_count: u64,
}

impl Snapshot {
    pub fn status(&self, id: Id) -> Option<Status> {
        self.rows
            .get(&id)
            .map(|s| s.status(self.now, self.connected))
    }
    fn push(&mut self, event: Event) {
        self.event_count += 1;
        if self.events.len() >= 256 {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }
}

#[derive(Default)]
pub struct Timing {
    pub project: BTreeMap<Id, Option<Rule>>,
    pub view: Snapshot,
    pub overrides: BTreeMap<String, BTreeMap<Id, Option<Rule>>>,
    interface: String,
    defaults: BTreeMap<Id, Rule>,
    loss: u64,
    bus_down: bool,
}

impl Timing {
    pub fn connect(&mut self, interface: &str, parser: &CanParser, now: u64) {
        self.interface = interface.to_owned();
        self.defaults = dbc_rules(parser);
        self.loss = 0;
        self.bus_down = false;
        self.view = Snapshot {
            now,
            connected: true,
            ..Default::default()
        };
        for (&id, &rule) in &self.defaults {
            self.view.rows.insert(
                id,
                Stats {
                    rule: Some(rule),
                    since: now,
                    ..Default::default()
                },
            );
        }
        if !self.project.is_empty() {
            self.overrides
                .entry(interface.to_owned())
                .or_insert_with(|| self.project.clone());
        }
        if let Some(custom) = self.overrides.get(interface) {
            for (&id, &rule) in custom {
                self.view.rows.insert(
                    id,
                    Stats {
                        rule,
                        since: now,
                        ..Default::default()
                    },
                );
            }
        }
    }
    pub fn disconnect(&mut self) {
        self.view.connected = false;
    }
    pub fn configure(
        &mut self,
        id: Id,
        setting: Option<Option<Rule>>,
        now: u64,
    ) -> Result<(), String> {
        if !self.view.connected {
            return Err("Connect to the target interface first.".into());
        }
        if id.0 > if id.1 { 0x1fff_ffff } else { 0x7ff } {
            return Err("ID exceeds the selected format.".into());
        }
        let entries = self.overrides.entry(self.interface.clone()).or_default();
        let rule = if let Some(value) = setting {
            let rule = value.map(Rule::validate).transpose()?;
            entries.insert(id, rule);
            rule
        } else {
            entries.remove(&id);
            self.defaults.get(&id).copied()
        };
        let stats = self.view.rows.entry(id).or_default();
        stats.rule = rule;
        stats.since = now.max(self.view.now);
        stats.outage = false;
        stats.gap = self.bus_down;
        Ok(())
    }
    pub fn coverage(&mut self, health: Health) {
        let down = health.latest.bus_down();
        if self.loss != health.lost() || (down && !self.bus_down) {
            for stats in self.view.rows.values_mut() {
                stats.gap = true;
                stats.stamp = None;
            }
        }
        self.loss = health.lost();
        self.bus_down = down;
    }
    // Check the armed ID before unrelated traffic evicts any prehistory.
    pub fn check_one(&mut self, id: Id, now: u64) {
        if self.view.connected
            && let Some(at) = self.view.rows.get_mut(&id).and_then(|s| s.check(now))
        {
            self.view.push(Event {
                at,
                id,
                change: Change::Timeout,
            });
        }
    }
    pub fn advance(&mut self, now: u64) {
        if !self.view.connected {
            return;
        }
        self.view.now = self.view.now.max(now);
        let mut transitions = Vec::new();
        for (&id, stats) in &mut self.view.rows {
            if let Some(at) = stats.check(self.view.now) {
                transitions.push(Event {
                    at,
                    id,
                    change: Change::Timeout,
                });
            }
        }
        transitions.sort_by_key(|e| e.at);
        for e in transitions {
            self.view.push(e);
        }
    }
    pub fn receive(&mut self, frame: &CanFrame, now: u64) {
        if !self.view.connected || frame.is_rtr() || frame.is_error() {
            return;
        }
        let id = Id::of(frame);
        let now = now.max(self.view.now);
        self.view.now = now;
        let stats = self.view.rows.entry(id).or_default();
        let deadline = stats.check(now);
        stats.fd_count += u64::from(frame.fd_flags.is_some());
        let recovered = stats.observe(now, frame.timestamp().unwrap_or(now));
        stats.gap = self.bus_down;
        if let Some(at) = deadline {
            self.view.push(Event {
                at,
                id,
                change: Change::Timeout,
            });
        }
        if recovered {
            self.view.push(Event {
                at: now,
                id,
                change: Change::Recovery,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::Metrics;

    const RULE: Rule = Rule {
        period_ms: 10,
        timeout_ms: 30,
        grace_ms: 50,
    };
    const ID: Id = Id(0x123, false);

    fn observed(timing: &mut Timing, arrival: u64, stamp: u64) {
        let mut sample = CanFrame::new(ID.0, &[0]).unwrap();
        sample.set_timestamp(Some(stamp));
        timing.receive(&sample, arrival);
    }

    #[test]
    fn clock_drives_late_missing_and_exactly_one_recovery_despite_reordering() {
        let mut timing = Timing::default();
        timing.connect("bench", &CanParser::default(), 0);
        timing.configure(ID, Some(Some(RULE)), 0).unwrap();
        for (arrival, stamp) in [(100, 1000), (10_100, 10_000), (20_100, 21_000)] {
            observed(&mut timing, arrival, stamp);
        }
        let stats = &timing.view.rows[&ID];
        assert_eq!(
            (
                stats.count,
                stats.min,
                stats.max,
                stats.mean,
                stats.jitter()
            ),
            (3, 9_000, 11_000, 10_000., 1_000.)
        );
        timing.advance(30_101);
        assert_eq!(timing.view.status(ID), Some(Status::Late));
        timing.advance(50_101);
        timing.advance(70_000);
        assert_eq!(timing.view.status(ID), Some(Status::Missing));
        observed(&mut timing, 80_000, 19_000);
        assert_eq!(timing.view.status(ID), Some(Status::Missing));
        assert_eq!(timing.view.rows[&ID].count, 4);
        assert_eq!(timing.view.rows[&ID].age(80_000), 59_900);
        observed(&mut timing, 90_000, 91_000);
        observed(&mut timing, 100_000, 101_000);
        assert_eq!(timing.view.rows[&ID].max, 70_000);
        assert_eq!(timing.view.status(ID), Some(Status::Current));
        assert_eq!(
            timing
                .view
                .events
                .iter()
                .map(|e| (e.change, e.at))
                .collect::<Vec<_>>(),
            [(Change::Timeout, 50_100), (Change::Recovery, 90_000)]
        );
        observed(&mut timing, 200_000, 201_000);
        assert_eq!(timing.view.events.len(), 4);
    }

    #[test]
    fn never_seen_grace_and_overrides_are_scoped_to_bus_and_identifier_format() {
        let mut timing = Timing::default();
        let parser = CanParser::default();
        timing.connect("a", &parser, 0);
        timing.configure(ID, Some(Some(RULE)), 0).unwrap();
        let ext = Id(ID.0, true);
        timing.receive(&CanFrame::new_eff(ID.0, &[]).unwrap(), 100);
        timing.advance(49_999);
        assert_eq!(timing.view.status(ID), Some(Status::Starting));
        timing.advance(50_000);
        timing.advance(1_000_000);
        assert_eq!(timing.view.status(ID), Some(Status::Never));
        assert_eq!(timing.view.status(ext), Some(Status::Event));
        assert_eq!(timing.view.events.len(), 1);
        timing.disconnect();
        timing.advance(2_000_000);
        assert_eq!(timing.view.status(ID), Some(Status::Disconnected));
        timing.connect("b", &parser, 2_000_000);
        assert!(timing.view.rows.is_empty());
        timing.connect("a", &parser, 3_000_000);
        assert_eq!(timing.view.status(ID), Some(Status::Starting));
        assert!(timing.view.events.is_empty());
    }

    #[test]
    fn lost_coverage_is_not_a_missing_node() {
        let mut timing = Timing::default();
        timing.connect("a", &CanParser::default(), 0);
        timing.configure(ID, Some(Some(RULE)), 0).unwrap();
        observed(&mut timing, 0, 0);
        let mut health = Health::default();
        health.update(Metrics {
            local_drops: Some(2),
            ..Default::default()
        });
        timing.coverage(health);
        timing.advance(100_000);
        assert_eq!(timing.view.status(ID), Some(Status::Gap));
        assert!(timing.view.events.is_empty());
        observed(&mut timing, 110_000, 110_000);
        assert_eq!(timing.view.status(ID), Some(Status::Current));
        assert_eq!(timing.view.rows[&ID].intervals, 0);
        health.latest.bus = Some("bus-off");
        timing.coverage(health);
        timing.advance(200_000);
        assert_eq!(timing.view.status(ID), Some(Status::Gap));
        assert!(timing.view.events.is_empty());
    }

    #[test]
    fn cycle_attributes_and_imu_overrides() {
        let mut timing = Timing::default();
        let mut parser = CanParser::new();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("timing.dbc");
        std::fs::write(&path,concat!(include_str!("../tests/multiplex.dbc"),
            "\nBA_DEF_ BO_ \"GenMsgCycleTime\" INT 0 10000;\nBA_ \"GenMsgCycleTime\" BO_ 291 10;\n")).unwrap();
        parser.open_dbc(path.display().to_string()).unwrap();
        timing.connect("bench", &parser, 0);
        assert_eq!(timing.view.rows[&ID].rule.unwrap().timeout_ms, 30);
        timing.configure(ID, Some(None), 0).unwrap();
        timing.advance(500_000);
        assert_eq!(timing.view.status(ID), Some(Status::Event));
        timing.configure(ID, None, 500_000).unwrap();
        assert_eq!(timing.view.status(ID), Some(Status::Starting));
        parser.open_dbc("examples/imu.dbc".into()).unwrap();
        timing.connect("imu", &parser, 0);
        let gyro = Id(0x80002, true);
        assert!(timing.view.rows.is_empty());
        timing.configure(gyro, Some(Some(RULE)), 0).unwrap();
        timing.advance(60_000);
        assert_eq!(timing.view.status(gyro), Some(Status::Never));
        assert!(
            timing
                .configure(
                    gyro,
                    Some(Some(Rule {
                        period_ms: 0,
                        ..RULE
                    })),
                    0
                )
                .is_err()
        );
    }
}
