//! The pinned cross-can Linux conversion strips error payloads. Use the same
//! SocketCAN library directly for the active socket to keep the original packet
//! and the socket-local overflow counter together.
use crate::{
    frame,
    health::{Metrics, Monitor},
    provenance::{Change, Event, Metadata, Source},
};
use crosscan::{CanInterface, can::CanFrame};
use socketcan::{
    CanSocket, Socket, SocketOptions,
    nl::{self, CanState},
};
use std::{io, os::fd::AsRawFd};
use tokio::io::unix::AsyncFd;

pub struct LinuxCan {
    socket: AsyncFd<CanSocket>,
    name: String,
    monitor: Monitor,
    error_data: [u8; 8],
    error_len: usize,
    drops: Option<u64>,
    meta: Metadata,
}

fn metrics(name: &str) -> Metrics {
    let Some(details) = nl::CanInterface::open(name)
        .ok()
        .and_then(|iface| iface.details().ok())
    else {
        return Metrics::default();
    };
    let can = details.can;
    Metrics {
        bus: can.state.map(|state| match state {
            CanState::ErrorActive => "error-active",
            CanState::ErrorWarning => "error-warning",
            CanState::ErrorPassive => "error-passive",
            CanState::BusOff => "bus-off",
            CanState::Stopped => "stopped",
            CanState::Sleeping => "sleeping",
        }),
        rx_errors: can.berr_counter.map(|c| u32::from(c.rxerr)),
        tx_errors: can.berr_counter.map(|c| u32::from(c.txerr)),
        ..Default::default()
    }
}

struct Packet {
    bytes: [u8; 16],
    overflow: Option<u32>,
    stamp: Option<u64>,
    local: bool,
}

impl Packet {
    fn metadata(&self) -> Metadata {
        let kernel = self.stamp.is_some();
        Metadata {
            event: if self.local { Event::Local } else { Event::Rx },
            source: if kernel { Source::Socket } else { Source::App },
            change: if kernel {
                Change::Stable
            } else {
                Change::Fallback
            },
        }
    }
}

fn receive(socket: &impl AsRawFd) -> io::Result<Packet> {
    let mut bytes = [0u8; 16];
    let mut control = [0usize; 16];
    let mut payload = libc::iovec {
        iov_base: bytes.as_mut_ptr().cast(),
        iov_len: bytes.len(),
    };
    // SAFETY: zero is a valid empty msghdr. The iovec and aligned ancillary
    // storage are writable and live for recvmsg and the header traversal.
    let mut header: libc::msghdr = unsafe { std::mem::zeroed() };
    header.msg_iov = &mut payload;
    header.msg_iovlen = 1;
    header.msg_control = control.as_mut_ptr().cast();
    header.msg_controllen = std::mem::size_of_val(&control);
    // SAFETY: the socket is borrowed for the entire call and all advertised
    // capacities exactly match the backing arrays above.
    let received = unsafe { libc::recvmsg(socket.as_raw_fd(), &mut header, libc::MSG_DONTWAIT) };
    if received < 0 {
        return Err(io::Error::last_os_error());
    }
    if received as usize != bytes.len() || header.msg_flags & libc::MSG_TRUNC != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid classic CAN packet length",
        ));
    }
    let mut overflow = None;
    let mut stamp = None;
    // SAFETY: CMSG helpers iterate the kernel-provided lengths in the same
    // control buffer. Check the type and payload size before each read.
    unsafe {
        let mut c = libc::CMSG_FIRSTHDR(&header);
        while !c.is_null() {
            if (*c).cmsg_level == libc::SOL_SOCKET
                && (*c).cmsg_type == libc::SO_RXQ_OVFL
                && (*c).cmsg_len >= libc::CMSG_LEN(4) as usize
            {
                overflow = Some(libc::CMSG_DATA(c).cast::<u32>().read_unaligned());
            }
            if (*c).cmsg_level == libc::SOL_SOCKET
                && (*c).cmsg_type == libc::SCM_TIMESTAMPNS
                && (*c).cmsg_len
                    >= libc::CMSG_LEN(std::mem::size_of::<libc::timespec>() as u32) as usize
            {
                let ts = libc::CMSG_DATA(c).cast::<libc::timespec>().read_unaligned();
                if (0..1_000_000_000).contains(&ts.tv_nsec) {
                    stamp = u64::try_from(ts.tv_sec)
                        .ok()
                        .and_then(|s| s.checked_mul(1_000_000))
                        .and_then(|s| s.checked_add(ts.tv_nsec as u64 / 1000));
                }
            }
            c = libc::CMSG_NXTHDR(&header, c);
        }
    }
    Ok(Packet {
        bytes,
        overflow,
        stamp,
        local: header.msg_flags & (libc::MSG_DONTROUTE | libc::MSG_CONFIRM) != 0,
    })
}

fn parse(bytes: &[u8; 16]) -> io::Result<CanFrame> {
    let raw = u32::from_ne_bytes(bytes[..4].try_into().unwrap());
    let length = usize::from(bytes[4]);
    let invalid = |e| io::Error::new(io::ErrorKind::InvalidData, e);
    let data = bytes
        .get(8..8 + length)
        .ok_or_else(|| invalid("Invalid CAN payload length"))?;
    let id = raw & libc::CAN_EFF_MASK;
    let extended = raw & libc::CAN_EFF_FLAG != 0;
    if raw & libc::CAN_ERR_FLAG != 0 {
        CanFrame::new_error(id)
    } else if raw & libc::CAN_RTR_FLAG != 0 {
        CanFrame::new_remote(id, length, extended)
    } else if extended {
        CanFrame::new_eff(id, data)
    } else {
        CanFrame::new(id, data)
    }
    .map_err(invalid)
}

impl LinuxCan {
    pub fn metrics_snapshot(&self) -> Metrics {
        Metrics {
            local_drops: self.drops,
            ..self.monitor.latest()
        }
    }

    pub fn received(&self, frame: CanFrame) -> frame::CanFrame {
        let mut frame: frame::CanFrame = if frame.is_error() {
            let mut error = frame::CanFrame::error(frame.id(), &self.error_data[..self.error_len])
                .expect("validated classic error");
            error.set_timestamp(frame.timestamp());
            error
        } else {
            frame.into()
        };
        frame.meta = self.meta;
        frame
    }
}

impl CanInterface for LinuxCan {
    async fn open(name: &str) -> io::Result<Self> {
        let socket = CanSocket::open(name)?;
        socket.set_error_filter_accept_all()?;
        socket.set_nonblocking(true)?;
        // An unavailable socket clock is represented on each event.
        let _ = socket.set_socket_option(libc::SOL_SOCKET, libc::SO_TIMESTAMPNS, &1_i32);
        let drops = socket
            .set_socket_option(libc::SOL_SOCKET, libc::SO_RXQ_OVFL, &1_i32)
            .ok()
            .map(|_| 0);
        let name = name.to_owned();
        let device = name.clone();
        let monitor = Monitor::start(metrics(&name), move || {
            let device = device.clone();
            async move {
                tokio::task::spawn_blocking(move || metrics(&device))
                    .await
                    .unwrap_or_default()
            }
        });
        Ok(Self {
            socket: AsyncFd::new(socket)?,
            name,
            monitor,
            error_data: [0; 8],
            error_len: 0,
            drops,
            meta: Metadata::default(),
        })
    }
    async fn get_bitrate(&mut self) -> io::Result<Option<u32>> {
        nl::CanInterface::open(&self.name)?
            .bit_rate()
            .map_err(|e| io::Error::other(e.to_string()))
    }
    async fn read_frame(&mut self) -> io::Result<CanFrame> {
        let packet = self
            .socket
            .async_io(tokio::io::Interest::READABLE, receive)
            .await?;
        if let Some(n) = packet.overflow
            && let Some(previous) = &mut self.drops
        {
            *previous += u64::from(n.wrapping_sub(*previous as u32));
        }
        let mut frame = parse(&packet.bytes)?;
        self.meta = packet.metadata();
        frame.set_timestamp(packet.stamp);
        if frame.is_error() {
            self.error_len = packet.bytes[4] as usize;
            self.error_data.copy_from_slice(&packet.bytes[8..]);
        }
        Ok(frame)
    }
    async fn write_frame(&mut self, frame: CanFrame) -> io::Result<()> {
        let frame: socketcan::CanFrame = frame.into();
        self.socket
            .async_io(tokio::io::Interest::WRITABLE, |socket| {
                socket.write_frame(&frame)
            })
            .await
    }
}

#[test]
fn socketcan_ancillary_timestamp_survives_delayed_delivery_and_missing_clock() {
    use std::{
        os::unix::net::UnixDatagram,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };
    let (tx, rx) = UnixDatagram::pair().unwrap();
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(&0x123u32.to_ne_bytes());
    bytes[4] = 1;
    bytes[8] = 42;
    tx.send(&bytes).unwrap();
    let fallback = receive(&rx).unwrap();
    assert_eq!(fallback.metadata().change, Change::Fallback);
    let yes = 1_i32;
    // SAFETY: the socket and i32 stay live for this call.
    assert_eq!(
        unsafe {
            libc::setsockopt(
                rx.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_TIMESTAMPNS,
                (&yes as *const i32).cast(),
                std::mem::size_of_val(&yes) as _,
            )
        },
        0
    );
    tx.send(&bytes).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    let mut packet = receive(&rx).unwrap();
    assert_eq!(packet.metadata().source, Source::Socket);
    assert!(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_micros()
            >= u128::from(packet.stamp.unwrap()) + 10_000
    );
    let rxmeta = packet.metadata();
    packet.local = true;
    assert_eq!(packet.metadata().event, Event::Local);
    assert_eq!(rxmeta.event, Event::Rx);
    assert_eq!(
        parse(&packet.bytes).unwrap(),
        parse(&fallback.bytes).unwrap()
    );
}

#[test]
fn socketcan_preserves_full_error_mask_and_validates_lengths() {
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(&(libc::CAN_ERR_FLAG | 0x20_040).to_ne_bytes());
    bytes[4] = 8;
    let error = parse(&bytes).unwrap();
    assert!(error.is_error());
    assert_eq!(error.id(), 0x20_040);
    bytes[4] = 9;
    assert!(parse(&bytes).is_err());
}
