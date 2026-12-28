//! Event-driven I/O and cyclic transmission, independent of UI refresh.
use crate::frame::CanFrame as Frame;
use crosscan::can::CanFrame;
use std::{
    collections::BTreeMap,
    io,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot},
    time::Instant,
};

/// The pinned cross-can interface only carries classic data. Keep FD frames
/// intact across the same queue, priority stop and provenance callbacks.
pub(crate) trait Transport {
    async fn read_bus(&mut self) -> io::Result<Frame>;
    async fn write_bus(&mut self, frame: &Frame) -> io::Result<()>;
}

pub enum Command {
    Send(CanFrame),
    SendFd(Frame),
    Schedule {
        key: u64,
        frame: CanFrame,
        period: Duration,
    },
    Cancel(u64),
}

pub enum Event {
    Received(io::Result<Frame>),
    Sent(Frame),
    WriteError(Frame, io::Error),
    Maintenance,
    Closed,
}

struct CyclicFrame {
    frame: CanFrame,
    period: Duration,
    deadline: Instant,
}

/// A web connection needs both an explicit TX selection and ongoing browser
/// updates. The transport checks the deadline even when the GUI is blocked.
#[derive(Clone, Default)]
pub(crate) struct WebTx(Arc<Mutex<Option<Instant>>>);

impl WebTx {
    const TIMEOUT: Duration = Duration::from_secs(2);

    pub fn arm(&self) {
        *self.0.lock().unwrap() = Some(Instant::now() + Self::TIMEOUT);
    }

    pub fn disarm(&self) {
        *self.0.lock().unwrap() = None;
    }

    pub fn allowed(&self) -> bool {
        self.0
            .lock()
            .unwrap()
            .is_some_and(|end| Instant::now() < end)
    }

    // A late heartbeat must never revive a previous cyclic schedule.
    pub fn renew(&self) -> bool {
        let mut deadline = self.0.lock().unwrap();
        let now = Instant::now();
        if deadline.is_some_and(|end| now < end) {
            *deadline = Some(now + Self::TIMEOUT);
            true
        } else {
            false
        }
    }
}

pub struct CanIo {
    pub web_tx: Option<WebTx>,
    pub before_write: Option<Box<dyn Fn(Frame) + Send + Sync>>,
    commands: mpsc::UnboundedReceiver<Command>,
    stops: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
    cyclic: BTreeMap<u64, CyclicFrame>,
    maintenance: Instant,
    timer: crate::deadline_timer::DeadlineTimer,
}

impl CanIo {
    pub fn new(
        commands: mpsc::UnboundedReceiver<Command>,
        stops: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
    ) -> Self {
        Self {
            web_tx: None,
            before_write: None,
            commands,
            stops,
            cyclic: BTreeMap::new(),
            maintenance: Instant::now(),
            timer: crate::deadline_timer::DeadlineTimer::new(),
        }
    }

    pub async fn next(&mut self, socket: &mut impl Transport) -> Event {
        loop {
            let deadline = self
                .cyclic
                .values()
                .map(|job| job.deadline)
                .min()
                .unwrap_or(self.maintenance)
                .min(self.maintenance);
            // All supported transports have cancellation-safe reads. Commands wake
            // an idle bus immediately; no queue mutex is held across device I/O.
            let command = tokio::select! {
                biased;
                // An in-flight device write finishes before we get here. Stop
                // takes priority over both queued commands and overdue deadlines.
                stop = self.stops.recv() => {
                    let Some(ack) = stop else { return Event::Closed };
                    self.cyclic.clear();
                    // Engine blocks new submissions until we acknowledge this drain.
                    while self.commands.try_recv().is_ok() {}
                    let _ = ack.send(());
                    continue;
                }
                command = self.commands.recv() => command,
                event = async {
                    // Fair selection keeps RX flowing even when writes take
                    // longer than the requested period, and TX flowing on a busy bus.
                    tokio::select! {
                        _ = self.timer.sleep_until(deadline) => None,
                        frame = socket.read_bus() => Some(frame),
                    }
                } => {
                    if let Some(frame) = event {
                        return Event::Received(frame);
                    }
                    let now = Instant::now();
                    if let Some(job) = self.cyclic.values_mut()
                        .filter(|job| job.deadline <= now).min_by_key(|job| job.deadline) {
                        let frame = job.frame.clone();
                        // Preserve the cadence, skipping missed slots instead of
                        // accumulating drift or bursting stale transmissions.
                        let remainder = now.duration_since(job.deadline).as_nanos() % job.period.as_nanos();
                        job.deadline = now + job.period - Duration::from_nanos(remainder as u64);
                        return self.write(socket, frame.into()).await;
                    }
                    self.maintenance = now + Duration::from_millis(100);
                    return Event::Maintenance;
                }
            };
            match command {
                Some(Command::Send(frame)) => return self.write(socket, frame.into()).await,
                Some(Command::SendFd(frame)) => return self.write(socket, frame).await,
                Some(Command::Schedule { key, frame, period }) => {
                    assert!(!period.is_zero());
                    self.cyclic.insert(
                        key,
                        CyclicFrame {
                            frame,
                            period,
                            deadline: Instant::now(),
                        },
                    );
                }
                Some(Command::Cancel(key)) => {
                    self.cyclic.remove(&key);
                }
                None => return Event::Closed,
            }
        }
    }

    async fn write(&mut self, socket: &mut impl Transport, frame: Frame) -> Event {
        if self.web_tx.as_ref().is_some_and(|tx| !tx.allowed()) {
            self.cyclic.clear();
            return Event::Maintenance;
        }
        if let Some(submit) = &self.before_write {
            submit(frame.clone());
        }
        match socket.write_bus(&frame).await {
            Ok(()) => Event::Sent(frame),
            Err(error) => Event::WriteError(frame, error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Socket {
        incoming: mpsc::UnboundedReceiver<CanFrame>,
    }

    impl Transport for Socket {
        async fn read_bus(&mut self) -> io::Result<Frame> {
            Ok(self.incoming.recv().await.unwrap().into())
        }
        async fn write_bus(&mut self, f: &Frame) -> io::Result<()> {
            if f.id() == 0x7ff {
                return Err(io::Error::other("test write failed"));
            }
            Ok(())
        }
    }

    fn setup() -> (
        mpsc::UnboundedSender<Command>,
        mpsc::UnboundedSender<oneshot::Sender<()>>,
        CanIo,
        mpsc::UnboundedSender<CanFrame>,
        Socket,
    ) {
        let (tx, rx) = mpsc::unbounded_channel();
        let (stops, control) = mpsc::unbounded_channel();
        let (incoming, frames) = mpsc::unbounded_channel();
        (
            tx,
            stops,
            CanIo::new(rx, control),
            incoming,
            Socket { incoming: frames },
        )
    }

    fn frame() -> CanFrame {
        CanFrame::new(0x123, &[1, 2, 3]).unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn web_timeout_stops_cyclic_and_queued_writes_without_a_ui_frame() {
        let (commands, _stops, mut io, _incoming, mut bus) = setup();
        let tx = WebTx::default();
        io.web_tx = Some(tx.clone());
        tx.arm();
        commands
            .send(Command::Schedule {
                key: 1,
                frame: frame(),
                period: Duration::from_millis(50),
            })
            .unwrap();
        assert!(matches!(io.next(&mut bus).await, Event::Sent(_)));
        tokio::time::advance(Duration::from_millis(1500)).await;
        assert!(tx.renew());
        tokio::time::advance(Duration::from_millis(1500)).await;
        assert!(matches!(io.next(&mut bus).await, Event::Sent(_)));
        tokio::time::advance(Duration::from_millis(500)).await;
        assert!(!tx.renew() && !tx.allowed());
        io.before_write = Some(Box::new(|_| panic!("TX submitted after expiry")));
        assert!(matches!(io.next(&mut bus).await, Event::Maintenance));
        assert!(io.cyclic.is_empty());
        commands.send(Command::Send(frame())).unwrap();
        assert!(matches!(io.next(&mut bus).await, Event::Maintenance));
        commands
            .send(Command::SendFd(
                Frame::fd(0x123, false, 0, &[5; 12]).unwrap(),
            ))
            .unwrap();
        assert!(matches!(io.next(&mut bus).await, Event::Maintenance));
    }

    #[tokio::test]
    async fn fd_transport_preserves_rx_and_stop_preempts_queued_writes() {
        struct Mixed {
            rates: Option<crate::fd::Rates>,
            input: mpsc::UnboundedReceiver<Frame>,
            output: Vec<Frame>,
        }
        impl Transport for Mixed {
            async fn read_bus(&mut self) -> io::Result<Frame> {
                Ok(self.input.recv().await.unwrap())
            }
            async fn write_bus(&mut self, f: &Frame) -> io::Result<()> {
                if let Some(rates) = f.rates {
                    rates.validate(self.rates, f).map_err(io::Error::other)?;
                }
                self.output.push(f.clone());
                Ok(())
            }
        }
        let rates = crate::fd::Rates {
            nominal: 500_000,
            data: 2_000_000,
        };
        let (commands, stops, mut io, _, _) = setup();
        let (input, rx) = mpsc::unbounded_channel();
        let mut bus = Mixed {
            rates: None,
            input: rx,
            output: Vec::new(),
        };
        let mut f = Frame::fd(0x123, false, 1, &[0x5a; 64]).unwrap();
        f.rates = Some(rates);
        commands.send(Command::SendFd(f.clone())).unwrap();
        assert!(matches!(io.next(&mut bus).await, Event::WriteError(..)));
        assert!(bus.output.is_empty());
        bus.rates = Some(rates);
        for value in [Frame::from(frame()), f.clone()] {
            input.send(value.clone()).unwrap();
            loop {
                match io.next(&mut bus).await {
                    Event::Received(Ok(received)) => {
                        assert_eq!(received, value);
                        break;
                    }
                    Event::Maintenance => continue,
                    _ => panic!("Unexpected write"),
                }
            }
        }
        commands.send(Command::SendFd(f.clone())).unwrap();
        assert!(matches!(io.next(&mut bus).await,Event::Sent(ref value) if value==&f));
        assert_eq!(bus.output, [f.clone()]);
        commands.send(Command::SendFd(f.clone())).unwrap();
        let (ack, mut done) = oneshot::channel();
        stops.send(ack).unwrap();
        input.send(f.clone()).unwrap();
        let _ = io.next(&mut bus).await;
        done.try_recv().unwrap();
        commands.send(Command::SendFd(f)).unwrap();
        drop(stops);
        assert!(matches!(io.next(&mut bus).await, Event::Closed));
        assert_eq!(bus.output.len(), 1);
    }

    #[tokio::test]
    async fn provenance_failed_send_keeps_submitted_frame() {
        let (tx, _stop, mut io, _incoming, mut socket) = setup();
        let (observed, mut submissions) = mpsc::unbounded_channel();
        io.before_write = Some(Box::new(move |f| observed.send(f).unwrap()));
        let f = CanFrame::new(0x7ff, &[9]).unwrap();
        tx.send(Command::Send(f.clone())).unwrap();
        assert!(
            matches!(io.next(&mut socket).await,Event::WriteError(frame,_) if frame==Frame::from(f.clone()))
        );
        assert_eq!(submissions.try_recv().unwrap(), Frame::from(f));
    }

    async fn sent(io: &mut CanIo, socket: &mut Socket) {
        loop {
            match io.next(socket).await {
                Event::Sent(value) => {
                    assert_eq!(value.id(), 0x123);
                    return;
                }
                Event::Maintenance => {}
                _ => panic!("Expected transmission"),
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn send_and_close_wake_idle_read() {
        let (tx, stops, mut io, _incoming, mut socket) = setup();
        assert!(matches!(io.next(&mut socket).await, Event::Maintenance));
        let start = Instant::now();
        let sender = tx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(2)).await;
            sender.send(Command::Send(frame())).unwrap();
        });
        sent(&mut io, &mut socket).await;
        assert_eq!(start.elapsed(), Duration::from_millis(2));
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(2)).await;
            drop(stops);
        });
        assert!(matches!(io.next(&mut socket).await, Event::Closed));
        assert_eq!(start.elapsed(), Duration::from_millis(4));
    }

    #[tokio::test(start_paused = true)]
    async fn stop_preempts_backlog_and_expired_deadlines_and_keeps_rx_open() {
        let (tx, stops, mut io, incoming, mut socket) = setup();
        for key in 1..=2 {
            tx.send(Command::Schedule {
                key,
                frame: frame(),
                period: Duration::from_millis(5),
            })
            .unwrap();
        }
        sent(&mut io, &mut socket).await;
        sent(&mut io, &mut socket).await;
        tokio::time::advance(Duration::from_millis(50)).await;
        for key in 3..500 {
            tx.send(Command::Send(frame())).unwrap();
            tx.send(Command::Schedule {
                key,
                frame: frame(),
                period: Duration::from_millis(1),
            })
            .unwrap();
        }
        let (ack, mut stopped) = oneshot::channel();
        stops.send(ack).unwrap();
        assert!(matches!(io.next(&mut socket).await, Event::Maintenance));
        stopped.try_recv().unwrap();
        assert!(io.cyclic.is_empty() && io.commands.is_empty());
        incoming.send(frame()).unwrap();
        assert!(matches!(io.next(&mut socket).await, Event::Received(Ok(_))));
        assert!(matches!(io.next(&mut socket).await, Event::Maintenance));
        tx.send(Command::Send(frame())).unwrap();
        sent(&mut io, &mut socket).await;
        tx.send(Command::Send(frame())).unwrap();
        drop(stops);
        assert!(matches!(io.next(&mut socket).await, Event::Closed));
    }

    #[tokio::test(start_paused = true)]
    async fn cadence_skips_missed_slots_and_cancels_by_row() {
        let (tx, _stops, mut io, _incoming, mut socket) = setup();
        tx.send(Command::Schedule {
            key: 1,
            frame: frame(),
            period: Duration::from_millis(5),
        })
        .unwrap();
        let start = Instant::now();
        sent(&mut io, &mut socket).await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        sent(&mut io, &mut socket).await;
        assert_eq!(start.elapsed(), Duration::from_millis(5));
        tokio::time::advance(Duration::from_millis(52)).await;
        sent(&mut io, &mut socket).await;
        assert_eq!(start.elapsed(), Duration::from_millis(57));
        sent(&mut io, &mut socket).await;
        assert_eq!(start.elapsed(), Duration::from_millis(60));
        // Two rows may transmit the same CAN ID independently.
        tx.send(Command::Schedule {
            key: 2,
            frame: frame(),
            period: Duration::from_millis(7),
        })
        .unwrap();
        tx.send(Command::Cancel(1)).unwrap();
        sent(&mut io, &mut socket).await;
        assert_eq!(start.elapsed(), Duration::from_millis(60));
        sent(&mut io, &mut socket).await;
        assert_eq!(start.elapsed(), Duration::from_millis(67));
        tx.send(Command::Cancel(2)).unwrap();
        assert!(matches!(io.next(&mut socket).await, Event::Maintenance));
        assert!(io.cyclic.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn busy_receive_does_not_starve_transmit_or_maintenance() {
        let (tx, _stops, mut io, incoming, mut socket) = setup();
        tx.send(Command::Schedule {
            key: 1,
            frame: frame(),
            period: Duration::from_millis(5),
        })
        .unwrap();
        sent(&mut io, &mut socket).await;
        assert!(matches!(io.next(&mut socket).await, Event::Maintenance));
        incoming.send(frame()).unwrap();
        assert!(matches!(io.next(&mut socket).await, Event::Received(Ok(_))));
        tokio::time::advance(Duration::from_millis(5)).await;
        incoming.send(frame()).unwrap();
        // Either ordering is valid when both an RX frame and a TX deadline are ready.
        let first = io.next(&mut socket).await;
        let second = io.next(&mut socket).await;
        assert!(matches!(
            (&first, &second),
            (Event::Sent(_), Event::Received(Ok(_))) | (Event::Received(Ok(_)), Event::Sent(_))
        ));
    }
}
