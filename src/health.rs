//! The active receiver owns these readings. A load-monitor client's counters
//! and the broker's aggregate counters must never be added to recording loss.
use serde::Serialize;
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
use std::{future::Future, time::Duration};
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
use tokio::{sync::watch, task::JoinSet};

#[derive(Debug, Default, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Metrics {
    pub bus: Option<&'static str>,
    pub rx_errors: Option<u32>,
    pub tx_errors: Option<u32>,
    pub service_drops: Option<u64>,
    pub local_drops: Option<u64>,
}

impl Metrics {
    pub fn bus_down(self) -> bool {
        matches!(self.bus, Some("bus-off" | "stopped" | "sleeping"))
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Health {
    pub latest: Metrics,
    pub service_lost: u64,
    pub local_lost: u64,
    pub errors: u64,
    #[serde(skip)]
    previous_service: u64,
    #[serde(skip)]
    previous_local: u64,
}

impl Health {
    pub fn update(&mut self, reading: Metrics) {
        fn delta(now: Option<u64>, previous: &mut u64) -> u64 {
            let Some(value) = now else { return 0 };
            // Counters start at zero on a new subscription. A reset starts a
            // fresh interval. Missing measurements leave the baseline intact.
            let difference = value.checked_sub(*previous).unwrap_or(value);
            *previous = value;
            difference
        }
        self.service_lost += delta(reading.service_drops, &mut self.previous_service);
        self.local_lost += delta(reading.local_drops, &mut self.previous_local);
        self.latest = reading;
    }
    pub fn lost(self) -> u64 {
        self.service_lost + self.local_lost
    }
    pub fn description(self) -> String {
        let m = self.latest;
        let count =
            |value: Option<u64>| value.map_or_else(|| "unknown".to_owned(), |n| n.to_string());
        format!(
            "Bus {} · RX errors {} · TX errors {} · Error frames {} · Service drops {} · Local drops {}",
            m.bus.unwrap_or("unknown"),
            count(m.rx_errors.map(u64::from)),
            count(m.tx_errors.map(u64::from)),
            self.errors,
            count(m.service_drops.map(|_| self.service_lost)),
            count(m.local_drops.map(|_| self.local_lost))
        )
    }
}

/// Poll outside the RX/TX loop. Dropping the socket aborts the worker and
/// removes its snapshot so replies cannot cross a reconnect.
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
pub struct Monitor {
    latest: watch::Receiver<Metrics>,
    _worker: JoinSet<()>,
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
impl Monitor {
    pub fn start<F, Fut>(initial: Metrics, mut poll: F) -> Self
    where
        F: FnMut() -> Fut + Send + 'static,
        Fut: Future<Output = Metrics> + Send + 'static,
    {
        let (tx, latest) = watch::channel(initial);
        let mut worker = JoinSet::new();
        worker.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let reading = tokio::time::timeout(Duration::from_secs(2), poll())
                    .await
                    .unwrap_or_default();
                if tx.send(reading).is_err() {
                    break;
                }
            }
        });
        Self {
            latest,
            _worker: worker,
        }
    }
    pub fn latest(&self) -> Metrics {
        *self.latest.borrow()
    }
}

#[test]
fn drop_counters_survive_unavailable_samples_and_restart_without_underflow() {
    let mut health = Health::default();
    assert!(health.description().contains("RX errors unknown"));
    for (service, local) in [(Some(1), Some(0)), (None, Some(1)), (Some(1), Some(1))] {
        health.update(Metrics {
            service_drops: service,
            local_drops: local,
            ..Default::default()
        });
    }
    assert_eq!((health.service_lost, health.local_lost), (1, 1));
    health.update(Metrics {
        service_drops: Some(0),
        local_drops: Some(0),
        ..Default::default()
    });
    assert_eq!(health.lost(), 2);
    health = Health::default();
    assert_eq!(health.lost(), 0);
}
