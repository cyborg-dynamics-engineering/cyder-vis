//! The pinned cross-can Linux conversion strips error payloads. Use the same
//! SocketCAN library directly for the active socket to keep the original packet
//! and the socket-local overflow counter together.
use crate::{
    fd::Rates,
    frame::CanFrame,
    health::{Metrics, Monitor},
    provenance::{Change, Event, Metadata, Source},
};

use socketcan::{
    CanAddr, CanSocket, Socket, SocketOptions,
    nl::{self, CanState},
};
use std::{
    io,
    os::fd::{AsRawFd, FromRawFd},
    path::Path,
};
use tokio::io::unix::AsyncFd;

pub struct LinuxCan {
    socket: AsyncFd<CanSocket>,
    name: String,
    index: u32,
    monitor: Monitor,
    pub fd: Option<Rates>,
    pub fd_tx: bool,
    pub bitrate: u32,
    drops: Option<u64>,
}

fn link_details(index: u32) -> io::Result<nl::InterfaceDetails> {
    use neli::{
        attr::Attribute,
        consts::{
            nl::{NlmF, NlmFFlags},
            rtnl::{Arphrd, Iff, IffFlags, Ifla, RtAddrFamily, Rtm},
        },
        nl::{NlPayload, Nlmsghdr},
        rtnl::Ifinfomsg,
        socket::NlSocketHandle,
        types::RtBuffer,
    };

    // socketcan 3.5 binds every query to the process ID. Let Linux assign
    // a unique port per query and keep child processes from inheriting it.
    // SAFETY: socket takes integer constants and returns a new descriptor or -1.
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_ROUTE,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: this handle takes sole ownership of the new route socket.
    let mut socket = unsafe { NlSocketHandle::from_raw_fd(fd) };
    socket.bind(None, &[])?;
    let request = Ifinfomsg::new(
        RtAddrFamily::Unspecified,
        Arphrd::Netrom,
        index as i32,
        IffFlags::empty(),
        IffFlags::empty(),
        RtBuffer::new(),
    );
    socket
        .send(Nlmsghdr::new(
            None,
            Rtm::Getlink,
            NlmFFlags::new(&[NlmF::Request]),
            None,
            None,
            NlPayload::Payload(request),
        ))
        .map_err(io::Error::other)?;
    let reply = socket
        .recv::<Rtm, Ifinfomsg>()
        .map_err(io::Error::other)?
        .ok_or_else(|| io::Error::other("Missing interface details"))?;
    let link = reply.get_payload().map_err(io::Error::other)?;
    if link.ifi_index != index as i32 {
        return Err(io::Error::other("Unexpected interface index"));
    }
    let mut details = nl::InterfaceDetails::new(index);
    details.is_up = link.ifi_flags.contains(&Iff::Up);
    for attr in link.rtattrs.iter() {
        match attr.rta_type {
            Ifla::Ifname => {
                let name = std::ffi::CStr::from_bytes_until_nul(attr.rta_payload.as_ref())
                    .map_err(io::Error::other)?;
                details.name = Some(name.to_string_lossy().into_owned());
            }
            Ifla::Mtu => {
                let value = attr.get_payload_as::<u32>().map_err(io::Error::other)?;
                details.mtu = nl::Mtu::try_from(value).ok();
            }
            Ifla::Linkinfo => {
                details.can = nl::InterfaceCanParams::try_from(attr).map_err(io::Error::other)?
            }
            _ => {}
        }
    }
    Ok(details)
}

fn metrics(index: u32) -> Metrics {
    link_details(index).map_or_else(|_| Metrics::default(), |details| link_metrics(&details))
}

fn link_metrics(details: &nl::InterfaceDetails) -> Metrics {
    let can = &details.can;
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
    bytes: [u8; 72],
    fd: bool,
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
    let mut bytes = [0u8; 72];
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
    if !matches!(received, 16 | 72) || header.msg_flags & libc::MSG_TRUNC != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid or truncated CAN packet length",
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
        fd: received == 72,
        overflow,
        stamp,
        local: header.msg_flags & (libc::MSG_DONTROUTE | libc::MSG_CONFIRM) != 0,
    })
}

fn parse(bytes: &[u8]) -> io::Result<CanFrame> {
    let raw = u32::from_ne_bytes(bytes[..4].try_into().unwrap());
    let length = usize::from(bytes[4]);
    let invalid = |e| io::Error::new(io::ErrorKind::InvalidData, e);
    let data = bytes
        .get(8..8 + length)
        .ok_or_else(|| invalid("Invalid CAN payload length"))?;
    let id = raw & libc::CAN_EFF_MASK;
    let extended = raw & libc::CAN_EFF_FLAG != 0;
    let frame = if bytes.len() == 72 {
        if raw & (libc::CAN_ERR_FLAG | libc::CAN_RTR_FLAG) != 0 {
            return Err(invalid("Invalid flags for CAN FD"));
        }
        CanFrame::fd(id, extended, bytes[5], data)
    } else if raw & libc::CAN_ERR_FLAG != 0 {
        CanFrame::error(id, data)
    } else if raw & libc::CAN_RTR_FLAG != 0 {
        CanFrame::new_remote(id, length, extended)
    } else if extended {
        CanFrame::new_eff(id, data)
    } else {
        CanFrame::new(id, data)
    }
    .map_err(invalid)?;
    if bytes.len() == 16 && length == 8 && (9..=15).contains(&bytes[7]) && !frame.is_error() {
        frame.with_raw_dlc(bytes[7]).map_err(invalid)
    } else {
        Ok(frame)
    }
}

impl LinuxCan {
    pub fn metrics_snapshot(&self) -> Metrics {
        Metrics {
            local_drops: self.drops,
            ..self.monitor.latest()
        }
    }

    pub async fn open(name: &str) -> io::Result<Self> {
        let addr = CanAddr::from_iface(name)?;
        let index = addr.as_ref().can_ifindex as u32;
        let details = link_details(index)?;
        let initial = link_metrics(&details);
        let (bitrate, fd, fd_tx) = capabilities(details, Path::new("/sys/class/net"))?;
        let socket = CanSocket::open_addr(&addr)?;
        if fd.is_some() {
            socket
                .set_socket_option(libc::SOL_CAN_RAW, libc::CAN_RAW_FD_FRAMES, &1_i32)
                .map_err(|e| {
                    io::Error::new(
                        e.kind(),
                        format!("Cannot enable mixed classic and FD reception: {e}"),
                    )
                })?;
        }
        socket.set_error_filter_accept_all()?;
        socket.set_nonblocking(true)?;
        // An unavailable socket clock is represented on each event.
        let _ = socket.set_socket_option(libc::SOL_SOCKET, libc::SO_TIMESTAMPNS, &1_i32);
        let drops = socket
            .set_socket_option(libc::SOL_SOCKET, libc::SO_RXQ_OVFL, &1_i32)
            .ok()
            .map(|_| 0);
        let monitor = Monitor::start(initial, move || async move {
            tokio::task::spawn_blocking(move || metrics(index))
                .await
                .unwrap_or_default()
        });
        let connection = Self {
            socket: AsyncFd::new(socket)?,
            name: name.to_owned(),
            index,
            monitor,
            fd,
            fd_tx,
            bitrate,
            drops,
        };
        connection.check_link()?;
        Ok(connection)
    }

    pub fn check_link(&self) -> io::Result<()> {
        let replaced = || {
            io::Error::new(
                io::ErrorKind::NotConnected,
                "Interface disappeared or was replaced",
            )
        };
        let addr = CanAddr::from_iface(&self.name).map_err(|_| replaced())?;
        if addr.as_ref().can_ifindex as u32 != self.index {
            return Err(replaced());
        }
        // SAFETY: a zeroed ifreq is a valid request. The interface name was
        // accepted by if_nametoindex, and the borrowed socket and request live
        // through the ioctl. On success the kernel writes ifru_flags.
        let up = unsafe {
            let mut request: libc::ifreq = std::mem::zeroed();
            for (out, byte) in request.ifr_name.iter_mut().zip(self.name.bytes()) {
                *out = byte as libc::c_char;
            }
            if libc::ioctl(self.socket.as_raw_fd(), libc::SIOCGIFFLAGS, &mut request) < 0 {
                return Err(io::Error::last_os_error());
            }
            i32::from(request.ifr_ifru.ifru_flags) & libc::IFF_UP != 0
        };
        if !up {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "Interface is down",
            ));
        }
        Ok(())
    }
    pub async fn get_bitrate(&mut self) -> io::Result<Option<u32>> {
        Ok(Some(self.bitrate))
    }
    pub async fn read_frame(&mut self) -> io::Result<CanFrame> {
        let packet = self
            .socket
            .async_io(tokio::io::Interest::READABLE, receive)
            .await?;
        if let Some(n) = packet.overflow
            && let Some(previous) = &mut self.drops
        {
            *previous += u64::from(n.wrapping_sub(*previous as u32));
        }
        packet.frame(self.fd)
    }
}

impl Packet {
    fn frame(&self, rates: Option<Rates>) -> io::Result<CanFrame> {
        if self.fd && rates.is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "FD packet on a classic-only connection",
            ));
        }
        let mut frame = parse(&self.bytes[..if self.fd { 72 } else { 16 }])?;
        if self.fd {
            frame.rates = rates;
        }
        frame.meta = self.metadata();
        frame.set_timestamp(self.stamp);
        Ok(frame)
    }
}

// socketcan 3.5 only decodes MTUs of 16 and 72. Newer vcan links default
// to CANXL_MTU. Verify the link identity before using its raw size from sysfs.
fn link_mtu(details: &nl::InterfaceDetails, net: &Path) -> Option<usize> {
    if let Some(mtu) = details.mtu {
        return Some(mtu as usize);
    }
    let link = net.join(details.name.as_deref()?);
    let read = |key: &str| {
        std::fs::read_to_string(link.join(key))
            .ok()?
            .trim()
            .parse::<usize>()
            .ok()
    };
    if read("type")? != usize::from(libc::ARPHRD_CAN) || read("ifindex")? != details.index as usize
    {
        return None;
    }
    read("mtu")
}

fn capabilities(
    details: nl::InterfaceDetails,
    net: &Path,
) -> io::Result<(u32, Option<Rates>, bool)> {
    if !details.is_up {
        return Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "Interface is down",
        ));
    }
    let mtu = link_mtu(&details, net);
    let can = details.can;
    let nominal = can.bit_timing.map_or(0, |t| t.bitrate);
    match mtu {
        Some(libc::CAN_MTU) => Ok((nominal, None, false)),
        Some(libc::CANFD_MTU | libc::CANXL_MIN_MTU..=libc::CANXL_MAX_MTU) => {
            let rates = Rates {
                nominal,
                data: can.data_bit_timing.map_or(0, |t| t.bitrate),
            };
            // On XL links subscribe only to classic and FD frames. FD writes
            // still require an explicitly reported FD configuration.
            let writable = details.mtu == Some(nl::Mtu::Fd)
                && rates.known()
                && can.ctrl_mode.is_some_and(|m| {
                    m.has_mode(nl::CanCtrlMode::Fd) && !m.has_mode(nl::CanCtrlMode::ListenOnly)
                })
                && !matches!(
                    can.state,
                    Some(CanState::BusOff | CanState::Sleeping | CanState::Stopped)
                );
            Ok((nominal, Some(rates), writable))
        }
        Some(_) => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "This interface uses an unsupported message size. Configure it for classic CAN or CAN FD.",
        )),
        None => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "CyderVis couldn’t read the supported message sizes. Restart the interface from Add interface…",
        )),
    }
}

fn encode_fd(frame: &CanFrame, active: Option<Rates>) -> io::Result<[u8; 72]> {
    let rates = frame
        .rates
        .ok_or_else(|| io::Error::other("Missing FD bitrates"))?;
    rates
        .validate(active, frame)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let mut packet = [0; 72];
    let raw = frame.id()
        | if frame.is_extended() {
            libc::CAN_EFF_FLAG
        } else {
            0
        };
    packet[..4].copy_from_slice(&raw.to_ne_bytes());
    packet[4] = frame.data().len() as u8;
    packet[5] = frame.fd_flags.unwrap();
    packet[8..8 + frame.data().len()].copy_from_slice(frame.data());
    Ok(packet)
}

impl crate::can_io::Transport for LinuxCan {
    async fn read_bus(&mut self) -> io::Result<CanFrame> {
        self.read_frame().await
    }
    async fn write_bus(&mut self, frame: &CanFrame) -> io::Result<()> {
        if frame.fd_flags.is_some() {
            // Re-read before a one-shot write in case the link was reconfigured.
            self.check_link()?;
            let (_, current, writable) =
                capabilities(link_details(self.index)?, Path::new("/sys/class/net"))?;
            if !self.fd_tx || !writable || current != self.fd {
                return Err(io::Error::other(
                    "FD configuration changed or TX unavailable. Reconnect and verify both rates.",
                ));
            }
            let packet = encode_fd(frame, current)?;
            return tokio::time::timeout(
                std::time::Duration::from_millis(100),
                self.socket
                    .async_io(tokio::io::Interest::WRITABLE, |socket| {
                        // SAFETY: the borrowed socket and the entire initialized frame
                        // remain valid for the nonblocking datagram send.
                        let n = unsafe {
                            libc::send(
                                socket.as_raw_fd(),
                                packet.as_ptr().cast(),
                                packet.len(),
                                libc::MSG_DONTWAIT,
                            )
                        };
                        if n < 0 {
                            Err(io::Error::last_os_error())
                        } else if n as usize != packet.len() {
                            Err(io::Error::other("Incomplete FD write"))
                        } else {
                            Ok(())
                        }
                    }),
            )
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "FD write timed out"))?;
        }
        let classic: socketcan::CanFrame = (**frame).clone().into();
        self.socket
            .async_io(tokio::io::Interest::WRITABLE, |socket| {
                socket.write_frame(&classic)
            })
            .await
    }
}

#[test]
fn virtual_can_with_an_xl_frame_size_accepts_classic_and_fd_reception() {
    use std::fs;
    let net = tempfile::tempdir().unwrap();
    let device = net.path().join("vcan0");
    fs::create_dir(&device).unwrap();
    fs::write(device.join("type"), "280\n").unwrap();
    fs::write(device.join("ifindex"), "4\n").unwrap();
    let mut link = nl::InterfaceDetails::new(4);
    link.name = Some("vcan0".into());
    link.is_up = true;
    let check = || capabilities(link.clone(), net.path());
    assert!(
        check()
            .unwrap_err()
            .to_string()
            .contains("Restart the interface")
    );
    for mtu in [libc::CANXL_MIN_MTU, 2060] {
        fs::write(device.join("mtu"), format!("{mtu}\n")).unwrap();
        assert_eq!(check().unwrap(), (0, Some(Rates::default()), false));
    }
    for mtu in [73, libc::CANXL_MAX_MTU + 1] {
        fs::write(device.join("mtu"), mtu.to_string()).unwrap();
        assert_eq!(check().unwrap_err().kind(), io::ErrorKind::Unsupported);
    }
    fs::write(device.join("mtu"), "2060").unwrap();
    fs::write(device.join("ifindex"), "5").unwrap();
    assert!(check().is_err());
    fs::write(device.join("ifindex"), "4").unwrap();
    fs::write(device.join("type"), "1").unwrap();
    assert!(check().is_err());
}

#[test]
fn fd_requires_the_reported_mtu_mode_and_both_rates_for_transmit() {
    use nl::{CanBitTiming, CanCtrlMode, CanCtrlModes, InterfaceDetails, Mtu};
    let capabilities = |link| capabilities(link, Path::new("/sys/class/net"));
    let mut link = InterfaceDetails::new(1);
    assert!(capabilities(link.clone()).is_err());
    link.is_up = true;
    assert!(capabilities(link.clone()).is_err());
    link.mtu = Some(Mtu::Standard);
    link.can.bit_timing = Some(CanBitTiming {
        bitrate: 500000,
        ..Default::default()
    });
    assert_eq!(capabilities(link.clone()).unwrap(), (500000, None, false));
    link.mtu = Some(Mtu::Fd);
    assert!(!capabilities(link.clone()).unwrap().2);
    link.can.data_bit_timing = Some(CanBitTiming {
        bitrate: 2000000,
        ..Default::default()
    });
    assert!(!capabilities(link.clone()).unwrap().2);
    link.can.ctrl_mode = Some(CanCtrlModes::from_mode(CanCtrlMode::Fd, true));
    assert!(capabilities(link.clone()).unwrap().2);
    link.can.state = Some(CanState::BusOff);
    assert!(!capabilities(link.clone()).unwrap().2);
    link.can.state = Some(CanState::ErrorActive);
    link.can
        .ctrl_mode
        .as_mut()
        .unwrap()
        .add(CanCtrlMode::ListenOnly, true);
    assert!(!capabilities(link).unwrap().2);
}

#[test]
fn fd_datagrams_distinguish_short_frames_classic_and_malformed_lengths() {
    use std::os::unix::net::UnixDatagram;
    let (tx, rx) = UnixDatagram::pair().unwrap();
    let rates = Rates {
        nominal: 500000,
        data: 2000000,
    };
    for (dlc, &len) in CanFrame::LENGTHS.iter().enumerate() {
        let mut f = CanFrame::fd(0x123, dlc % 2 == 1, 1, &vec![0xaa; len]).unwrap();
        f.rates = Some(rates);
        assert!(encode_fd(&f, None).is_err());
        let mut packet = encode_fd(&f, Some(rates)).unwrap();
        packet[5] |= 2;
        tx.send(&packet).unwrap();
        let raw = receive(&rx).unwrap();
        assert!(raw.frame(None).is_err());
        let got = raw.frame(Some(rates)).unwrap();
        assert_eq!(
            (got.fd_flags, got.dlc(), got.data(), got.is_extended()),
            (Some(3), dlc, f.data(), f.is_extended())
        );
    }
    let mut classic = [0; 16];
    classic[5] = 7;
    tx.send(&classic).unwrap();
    assert!(
        receive(&rx)
            .unwrap()
            .frame(Some(rates))
            .unwrap()
            .fd_flags
            .is_none()
    );
    let mut invalid = [0; 72];
    invalid[4] = 9;
    tx.send(&invalid).unwrap();
    assert!(receive(&rx).unwrap().frame(Some(rates)).is_err());
    tx.send(&[0; 73]).unwrap();
    assert!(receive(&rx).is_err());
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
        parse(&packet.bytes[..16]).unwrap(),
        parse(&fallback.bytes[..16]).unwrap()
    );
}

#[test]
fn concurrent_netlink_queries_each_get_link_details() {
    use std::sync::Barrier;
    let index = CanAddr::from_iface("lo").unwrap().as_ref().can_ifindex as u32;
    // Keep another route socket open while every worker queries the same link.
    let _busy =
        neli::socket::NlSocketHandle::connect(neli::consts::socket::NlFamily::Route, None, &[])
            .unwrap();
    let ready = &Barrier::new(8);
    std::thread::scope(|threads| {
        for _ in 0..8 {
            threads.spawn(move || {
                ready.wait();
                for _ in 0..16 {
                    assert_eq!(link_details(index).unwrap().name.as_deref(), Some("lo"));
                }
            });
        }
    });
}

#[test]
fn classical_packets_keep_raw_dlc_for_data_and_remote() {
    for (flags, raw) in [(0, 12), (libc::CAN_RTR_FLAG, 15)] {
        let mut bytes = [0; 16];
        bytes[..4].copy_from_slice(&(flags | 0x123).to_ne_bytes());
        bytes[4] = 8;
        bytes[7] = raw;
        let frame = parse(&bytes).unwrap();
        assert_eq!(frame.dlc(), usize::from(raw));
        assert_eq!(frame.is_rtr(), flags != 0);
        bytes[4] = 7;
        assert_eq!(parse(&bytes).unwrap().dlc(), 7);
    }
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
