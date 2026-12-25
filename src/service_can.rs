//! Adapter for the versioned, multi-client win-can-utils service.
use crate::{
    health::{Metrics, Monitor},
    provenance::{Change, Event, Metadata, Source},
    timestamps::Clock,
};
use crosscan::{CanInterface, can::CanFrame, protocol::*, service::ServiceClient};
use std::io;

pub struct ServiceCan {
    client: ServiceClient,
    hardware_clock: Clock,
    meta: Metadata,
    hardware_status: i32,
    monitor: Option<Monitor>,
}

impl ServiceCan {
    fn metrics(status: &Status) -> Metrics {
        Metrics {
            bus: match status.bus_state {
                BusState::Unknown => None,
                BusState::ErrorActive => Some("error-active"),
                BusState::ErrorWarning => Some("error-warning"),
                BusState::ErrorPassive => Some("error-passive"),
                BusState::BusOff => Some("bus-off"),
                BusState::Stopped => Some("stopped"),
            },
            rx_errors: status.hardware_rx_error_counter,
            tx_errors: status.hardware_tx_error_counter,
            ..Default::default()
        }
    }

    pub fn metrics_snapshot(&self) -> Metrics {
        let mut reading = self
            .monitor
            .as_ref()
            .map(Monitor::latest)
            .unwrap_or_default();
        reading.local_drops = Some(self.client.local_drops());
        reading
    }

    pub fn received(&self, frame: CanFrame) -> crate::frame::CanFrame {
        // The service v1 protocol only supplies an error mask.
        let mut frame = crate::frame::CanFrame::from(frame);
        frame.meta = self.meta;
        frame
    }

    /// 0 hidden (unsupported/unknown), 1 disabled, 2 waiting, 3 active, 4 fallback.
    pub fn hardware_timestamp_status(&self) -> i32 {
        self.hardware_status
    }

    fn status_from_capability(status: &Status) -> i32 {
        // A counter alone is insufficient: SLCAN timestamps may be software
        // generated. gs_usb reports the firmware HW_TIMESTAMP feature bit;
        // PCAN reports its device timestamp capability. Virtual clocks are not
        // transceiver clocks, even if a service reports a contradictory flag.
        if matches!(status.driver.as_str(), "gsusb" | "pcan")
            && status.capabilities.hardware_timestamps == Some(true)
        {
            if status.timestamps { 2 } else { 1 }
        } else {
            0
        }
    }
}

impl crate::can_io::Transport for ServiceCan {
    async fn read_bus(&mut self) -> io::Result<crate::frame::CanFrame> {
        let frame = self.read_frame().await?;
        Ok(self.received(frame))
    }
    async fn write_bus(&mut self, frame: &crate::frame::CanFrame) -> io::Result<()> {
        if frame.fd_flags.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "The service v1 protocol only supports classic CAN.",
            ));
        }
        self.write_frame((**frame).clone()).await
    }
}

impl CanInterface for ServiceCan {
    async fn open(name: &str) -> io::Result<Self> {
        Ok(Self {
            client: ServiceClient::connect(
                name,
                Subscription {
                    error_mask: 0x1fff_ffff,
                    ..Subscription::default()
                },
            )
            .await?,
            hardware_clock: Clock::default(),
            meta: Metadata::default(),
            hardware_status: 0,
            monitor: None,
        })
    }

    async fn get_bitrate(&mut self) -> io::Result<Option<u32>> {
        match self.client.request(Command::Status).await? {
            Reply::Status { status } if status.state == InterfaceState::Up => {
                self.hardware_status = Self::status_from_capability(&status);
                let id = self.client.client_id;
                let control = self.client.control();
                self.monitor = Some(Monitor::start(Self::metrics(&status), move || {
                    let control = control.clone();
                    async move {
                        let (status, clients) = tokio::join!(
                            control.request(Command::Status),
                            control.request(Command::Clients)
                        );
                        let mut metrics = match status {
                            Ok(Reply::Status { status }) => Self::metrics(&status),
                            _ => Metrics::default(),
                        };
                        if let Ok(Reply::Clients { clients }) = clients {
                            metrics.service_drops = clients
                                .iter()
                                .find(|c| c.client_id == id)
                                .map(|c| c.dropped);
                        }
                        metrics
                    }
                }));
                Ok(Some(status.bitrate))
            }
            Reply::Status { status } => Err(io::Error::new(
                io::ErrorKind::NotConnected,
                status
                    .last_error
                    .unwrap_or_else(|| format!("Interface is {:?}", status.state)),
            )),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Expected service status",
            )),
        }
    }

    async fn read_frame(&mut self) -> io::Result<CanFrame> {
        // next_event uses a channel receiver, so the UI's read timeout is cancellation safe.
        let event = self.client.next_event().await?;
        if self.hardware_status >= 2 && event.direction == Direction::Rx {
            self.hardware_status = if event.hardware_timestamp_us.is_some() {
                3
            } else {
                4
            };
        }
        let mut frame = event.frame.to_can()?;
        let (stamp, mut change) = self
            .hardware_clock
            .device(event.hardware_timestamp_us, event.timestamp_us);
        let hardware = event.hardware_timestamp_us.is_some();
        let local = event.direction == Direction::LocalTx;
        if !hardware && (local || self.hardware_status < 2) {
            change = Change::Stable;
        }
        self.meta = Metadata {
            event: if local { Event::Local } else { Event::Rx },
            source: if !hardware {
                Source::Host
            } else if self.hardware_status == 3 {
                Source::Hardware
            } else {
                Source::Device
            },
            change,
        };
        frame.set_timestamp(Some(stamp));
        Ok(frame)
    }

    async fn write_frame(&mut self, frame: CanFrame) -> io::Result<()> {
        match self
            .client
            .request(Command::Send {
                frame: Frame::from(&frame),
            })
            .await?
        {
            Reply::Ok => Ok(()),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Expected send acknowledgement",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{io::AsyncWriteExt, net::windows::named_pipe::ServerOptions};

    #[tokio::test]
    async fn service_status_send_and_cancelled_frame_read() {
        let name = format!("cydervis_test_{}", std::process::id());
        let mut pipe = ServerOptions::new()
            .first_pipe_instance(true)
            .create(pipe_name(&name).unwrap())
            .unwrap();
        let peer = tokio::spawn(async move {
            pipe.connect().await.unwrap();
            let mut status = Status {
                name: "test".into(),
                driver: "gsusb".into(),
                device: "auto".into(),
                bitrate: 500_000,
                desired_up: true,
                state: InterfaceState::Up,
                bus_state: BusState::ErrorActive,
                timestamps: true,
                capabilities: Capabilities {
                    hardware_timestamps: Some(true),
                    ..Default::default()
                },
                counters: Counters::default(),
                active_clients: 1,
                last_error: None,
                last_rx_timestamp_us: None,
                hardware_rx_error_counter: None,
                hardware_tx_error_counter: None,
            };
            assert_eq!(ServiceCan::status_from_capability(&status), 2);
            for driver in ["gsusb", "pcan", "slcan", "virtual"] {
                status.driver = driver.into();
                for capability in [None, Some(false), Some(true)] {
                    status.capabilities.hardware_timestamps = capability;
                    for enabled in [false, true] {
                        status.timestamps = enabled;
                        let supported =
                            ["gsusb", "pcan"].contains(&driver) && capability == Some(true);
                        assert_eq!(
                            ServiceCan::status_from_capability(&status),
                            if supported {
                                if enabled { 2 } else { 1 }
                            } else {
                                0
                            }
                        );
                    }
                }
            }
            status.driver = "gsusb".into();
            for _ in 0..3 {
                let request: Request = read_message(&mut pipe).await.unwrap();
                let reply = match request.command {
                    Command::Hello { subscription } => {
                        assert!(subscription.receive);
                        assert_eq!(subscription.error_mask, 0x1fff_ffff);
                        Reply::Hello {
                            client_id: 1,
                            status: status.clone(),
                        }
                    }
                    Command::Status => Reply::Status {
                        status: status.clone(),
                    },
                    Command::Send { frame } => {
                        assert_eq!(frame.id, 0x123);
                        assert_eq!(frame.data, [1, 2, 3]);
                        Reply::Ok
                    }
                    _ => panic!("Unexpected command"),
                };
                write_message(
                    &mut pipe,
                    &ServerMessage {
                        version: VERSION,
                        body: ServerBody::Reply {
                            id: request.id,
                            reply,
                        },
                    },
                )
                .await
                .unwrap();
            }
            let message = ServerMessage {
                version: VERSION,
                body: ServerBody::Frame {
                    event: FrameEvent {
                        sequence: 1,
                        frame: Frame::from(&CanFrame::new(0x456, &[4, 5]).unwrap()),
                        direction: Direction::Rx,
                        source_client_id: None,
                        timestamp_us: 123_456,
                        hardware_timestamp_us: None,
                    },
                },
            };
            let bytes = serde_json::to_vec(&message).unwrap();
            pipe.write_u32_le(bytes.len() as u32).await.unwrap();
            // Deliver the payload after the caller has cancelled a read.
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            pipe.write_all(&bytes).await.unwrap();
            pipe.flush().await.unwrap();
            // Host delivery times deliberately disagree with the hardware
            // spacing, including a valid zero counter and a host-only packet.
            for (index, (hardware, host)) in [
                (Some(0), 200_000),
                (Some(1000), 999_999),
                (Some(2000), 1_999_999),
                (None, 202_500),
                (Some(3000), 2_999_999),
            ]
            .into_iter()
            .enumerate()
            {
                let mut next = message.clone();
                if let ServerBody::Frame { event } = &mut next.body {
                    event.sequence = index as u64 + 2;
                    event.timestamp_us = host;
                    event.hardware_timestamp_us = hardware;
                }
                write_message(&mut pipe, &next).await.unwrap();
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        });
        let mut client = ServiceCan::open(&name).await.unwrap();
        assert_eq!(client.get_bitrate().await.unwrap(), Some(500_000));
        assert_eq!(client.hardware_timestamp_status(), 2);
        client
            .write_frame(CanFrame::new(0x123, &[1, 2, 3]).unwrap())
            .await
            .unwrap();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(10), client.read_frame())
                .await
                .is_err()
        );
        let frame = tokio::time::timeout(std::time::Duration::from_secs(2), client.read_frame())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(frame.id(), 0x456);
        assert_eq!(frame.data(), [4, 5]);
        assert_eq!(frame.timestamp(), Some(123_456));
        assert_eq!(client.hardware_timestamp_status(), 4);
        for expected in [200_000, 201_000, 202_000, 202_500, 203_000] {
            assert_eq!(
                client.read_frame().await.unwrap().timestamp(),
                Some(expected)
            );
            assert_eq!(
                client.hardware_timestamp_status(),
                if expected == 202_500 { 4 } else { 3 }
            );
        }
        peer.await.unwrap();
    }
}
