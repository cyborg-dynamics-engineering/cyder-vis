//! Classic CAN via a same-user Cyder CAN Utils server on macOS.
use crate::{
    can_io::Transport,
    frame::CanFrame,
    health::Metrics,
    provenance::{Change, Event, Metadata, Source},
};
use crosscan::{CanInterface, mac_can::MacCan};
use std::{
    io,
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::Path,
};

pub(crate) struct MacBus(MacCan);

impl MacBus {
    pub async fn open(name: &str) -> io::Result<Self> {
        MacCan::open(name).await.map(Self)
    }

    pub async fn open_reader(name: &str) -> io::Result<Self> {
        MacCan::connect_reader(name).await.map(Self)
    }

    pub async fn get_bitrate(&mut self) -> io::Result<Option<u32>> {
        self.0.get_bitrate().await
    }

    pub async fn read_frame(&mut self) -> io::Result<CanFrame> {
        let mut frame = CanFrame::from(self.0.read_frame().await?);
        // The local protocol carries an optional timestamp but no clock ID.
        frame.meta = Metadata {
            event: Event::Rx,
            source: if frame.timestamp().is_some() {
                Source::Unknown
            } else {
                Source::App
            },
            change: Change::Stable,
        };
        Ok(frame)
    }

    pub fn metrics_snapshot(&self) -> Metrics {
        // This protocol reports disconnects via EOF and has no drop counters.
        Metrics::default()
    }
}

impl Transport for MacBus {
    async fn read_bus(&mut self) -> io::Result<CanFrame> {
        self.read_frame().await
    }

    async fn write_bus(&mut self, frame: &CanFrame) -> io::Result<()> {
        if frame.fd_flags.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Cyder CAN Utils on macOS only supports classic CAN.",
            ));
        }
        self.0.write_frame((**frame).clone()).await
    }
}

pub fn valid_channel(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

pub fn running_names() -> Vec<String> {
    // SAFETY: geteuid has no arguments or preconditions.
    let uid = unsafe { libc::geteuid() };
    channels_in(Path::new(&format!("/tmp/win-can-utils-{uid}")), uid).unwrap_or_default()
}

fn channels_in(directory: &Path, uid: u32) -> io::Result<Vec<String>> {
    // Enforce the same ownership, mode and symlink rules as CrossCAN before scanning.
    let meta = directory.symlink_metadata()?;
    if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Ok(Vec::new());
    }
    Ok(std::fs::read_dir(directory)?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            if !entry.file_type().ok()?.is_socket() {
                return None;
            }
            let file = entry.file_name();
            let name = file
                .to_str()?
                .strip_prefix("can_")?
                .strip_suffix("_config_out.sock")?;
            valid_channel(name).then(|| name.to_ascii_lowercase())
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{DirBuilderExt, PermissionsExt},
        path::PathBuf,
        time::Duration,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::UnixListener,
    };

    #[tokio::test]
    async fn discovery_ignores_files_links_and_insecure_directories() -> io::Result<()> {
        let dir = tempfile::tempdir_in("/tmp")?;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
        let uid = dir.path().metadata()?.uid();
        let bind = |name: &str| UnixListener::bind(dir.path().join(name));
        let _config = bind("can_bus-a_config_config_out.sock")?;
        let _invalid = bind("can_bad.name_config_out.sock")?;
        let _data = bind("can2_can0_out.sock")?;
        fs::write(dir.path().join("can_file_config_out.sock"), [])?;
        std::os::unix::fs::symlink(
            "can_bus-a_config_config_out.sock",
            dir.path().join("can_link_config_out.sock"),
        )?;
        assert_eq!(channels_in(dir.path(), uid)?, ["bus-a_config"]);
        assert!(channels_in(dir.path(), uid.wrapping_add(1))?.is_empty());
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o750))?;
        assert!(channels_in(dir.path(), uid)?.is_empty());
        Ok(())
    }

    struct Endpoint(UnixListener, PathBuf);
    impl Endpoint {
        fn listen(dir: &Path, file: String) -> io::Result<Self> {
            let path = dir.join(file);
            Ok(Self(UnixListener::bind(&path)?, path))
        }
    }
    impl Drop for Endpoint {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.1);
        }
    }

    #[tokio::test]
    async fn checked_reader_and_duplex_share_a_channel_and_reject_fd() -> io::Result<()> {
        // SAFETY: geteuid has no arguments or preconditions.
        let uid = unsafe { libc::geteuid() };
        let dir = PathBuf::from(format!("/tmp/win-can-utils-{uid}"));
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        let meta = dir.symlink_metadata()?;
        assert!(meta.is_dir() && meta.uid() == uid && meta.mode() & 0o077 == 0);
        let name = format!("cv-test-{}-long-channel", std::process::id());
        let config = Endpoint::listen(&dir, format!("can_{name}_config_out.sock"))?;
        let input = Endpoint::listen(&dir, format!("can2_{name}_in.sock"))?;
        let output = Endpoint::listen(&dir, format!("can2_{name}_out.sock"))?;
        assert!(running_names().contains(&name));
        let serve_config = async {
            for _ in 0..3 {
                let (mut stream, _) = config.0.accept().await?;
                stream
                    .write_all(br#"{"version":"0.2.2","bitrate":500000,"admission":true}"#)
                    .await?;
            }
            Ok::<_, io::Error>(())
        };
        let server = async {
            // Standard ID 0x23, two data bytes, zero padding, DLC and flags.
            let payload = [0x23, 10, 255, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0];
            let (mut reader, _) = output.0.accept().await?;
            reader.write_u8(1).await?;
            let (mut duplex, _) = output.0.accept().await?;
            duplex.write_u8(1).await?;
            let (mut writer, _) = input.0.accept().await?;
            writer.write_u8(1).await?;
            for connection in [&mut reader, &mut duplex] {
                connection.write_u8(payload.len() as u8).await?;
                connection.write_all(&payload).await?;
            }
            let mut written = [0; 15];
            writer.read_exact(&mut written).await?;
            assert_eq!(written[..14], payload);
            assert_eq!(written[14], b'\n');
            Ok::<_, io::Error>(())
        };
        let clients = async {
            let mut monitor = MacBus::open_reader(&name).await?;
            let mut bus = MacBus::open(&name).await?;
            assert_eq!(bus.get_bitrate().await?, Some(500_000));
            let frame = bus.read_bus().await?;
            assert_eq!(frame, monitor.read_frame().await?);
            assert_eq!(frame.meta.event, Event::Rx);
            assert_eq!(frame.data(), [10, 255]);
            let fd = CanFrame::fd(0x23, false, 0, &[0; 12]).unwrap();
            assert_eq!(
                bus.write_bus(&fd).await.unwrap_err().kind(),
                io::ErrorKind::Unsupported
            );
            bus.write_bus(&frame).await?;
            assert_eq!(
                bus.read_bus().await.unwrap_err().kind(),
                io::ErrorKind::UnexpectedEof
            );
            Ok::<_, io::Error>(())
        };
        tokio::time::timeout(Duration::from_secs(5), async {
            tokio::try_join!(serve_config, server, clients)
        })
        .await??;
        Ok(())
    }
}
