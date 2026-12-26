use crate::system_tools::find_in_path;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::JoinHandle;

struct ManagedServer {
    child: Child,
    _executable: crate::canserver::Executable,
    log: PathBuf,
    #[cfg(target_os = "macos")]
    driver: String,
    #[cfg(target_os = "macos")]
    device: String,
}

#[derive(Default)]
pub struct InterfaceManager {
    job: Option<JoinHandle<Result<(), String>>>,
    servers: std::collections::HashMap<String, ManagedServer>,
}

pub struct StartOptions<'a> {
    pub interface: &'a str,
    pub bitrate: u32,
    pub virtual_bus: bool,
    pub create: bool,
    pub driver: &'a str,
    pub channel: &'a str,
    pub log: &'a Path,
}

pub fn linux_commands(
    interface: &str,
    bitrate: u32,
    virtual_bus: bool,
    create: bool,
) -> Result<Vec<Vec<String>>, String> {
    validate(interface, bitrate)?;
    let commands: Vec<Vec<&str>> = if create {
        if !virtual_bus {
            return Err("Physical CAN adapters must be connected before bringing them up.".into());
        }
        vec![
            vec!["link", "add", "dev", interface, "type", "vcan"],
            vec!["link", "set", "dev", interface, "up"],
        ]
    } else if virtual_bus {
        vec![
            vec!["link", "set", "dev", interface, "down"],
            vec!["link", "set", "dev", interface, "up"],
        ]
    } else {
        let rate = bitrate.to_string();
        return Ok(vec![
            vec!["link", "set", "dev", interface, "down"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            vec![
                "link", "set", "dev", interface, "type", "can", "bitrate", &rate,
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            vec!["link", "set", "dev", interface, "up"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
        ]);
    };
    Ok(commands
        .into_iter()
        .map(|args| args.into_iter().map(str::to_owned).collect())
        .collect())
}

fn validate(interface: &str, bitrate: u32) -> Result<(), String> {
    if interface.is_empty()
        || interface.len() > 15
        || !interface
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_- .".contains(&c) && c != b' ')
    {
        return Err(
            "Use an interface name of 1–15 letters, numbers, underscores, dots or hyphens.".into(),
        );
    }
    if bitrate == 0 || bitrate > 1_000_000 {
        return Err("Classic CAN bitrate must be between 1 and 1000000 bit/s.".into());
    }
    Ok(())
}

fn run_linux_batch(pkexec: &Path, ip: &Path, commands: &[Vec<String>]) -> Result<(), String> {
    use std::io::Write;

    // The command arguments come from linux_commands, which validates the interface name and bitrate.
    let mut batch = String::new();
    for args in commands {
        batch.push_str(&args.join(" "));
        batch.push('\n');
    }

    let mut child = Command::new(pkexec)
        .arg("--disable-internal-agent")
        .arg(ip)
        .args(["-batch", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let write_result = child.stdin.take().unwrap().write_all(batch.as_bytes());
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "Interface operation failed ({}): {}. Check authorization and that the device exists.",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim_end()
        ));
    }
    write_result.map_err(|e| e.to_string())
}

fn canserver_command(
    executable: &Path,
    driver: &str,
    name: &str,
    bitrate: u32,
    channel: &str,
) -> Command {
    let mut command = Command::new(executable);
    command.args([driver, "--bitrate", &bitrate.to_string(), "--name", name]);
    if !channel.trim().is_empty() {
        let flag = if cfg!(target_os = "macos") && driver == "slcan" {
            "--channel"
        } else {
            "--device"
        };
        command.args([flag, channel.trim()]);
    }
    command
}

impl InterfaceManager {
    // The macOS config endpoint only advertises bitrate and version. Associate
    // a device with a channel only while we own the child that started it.
    #[cfg(target_os = "macos")]
    pub fn identify(&self, service: &mut crate::interface_registry::RunningInterface) {
        if let Some(server) = self.servers.get(&service.name) {
            service.driver.clone_from(&server.driver);
            service.device.clone_from(&server.device);
        }
    }

    pub fn owns(&self, name: &str) -> bool {
        self.servers.contains_key(name)
    }

    pub fn has_servers(&self) -> bool {
        !self.servers.is_empty()
    }

    pub fn owned_names(&self) -> Vec<String> {
        self.servers.keys().cloned().collect()
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn start(&mut self, options: StartOptions<'_>) -> Result<(), String> {
        let StartOptions {
            interface,
            bitrate,
            virtual_bus,
            create,
            driver,
            channel,
            log,
        } = options;
        if cfg!(any(windows, target_os = "macos")) {
            #[cfg(target_os = "macos")]
            if !crate::mac_can::valid_channel(interface) || interface.eq_ignore_ascii_case("auto") {
                return Err("Choose a channel of 1–40 letters, digits, underscores or hyphens other than auto.".into());
            }
            crosscan::protocol::validate_name(interface).map_err(|e| e.to_string())?;
            if bitrate == 0 || bitrate > 1_000_000 {
                return Err("Bitrate must be 1–1000000 bit/s.".into());
            }
        } else {
            validate(interface, bitrate)?;
        }
        if self.job.is_some() {
            return Err("An interface operation is already in progress.".into());
        }
        let search = std::env::var_os("PATH").unwrap_or_default();
        if cfg!(target_os = "linux") {
            let ip =
                find_in_path("ip", &search).ok_or("Install iproute2 and ensure ip is on PATH.")?;
            let pkexec = find_in_path("pkexec", &search)
                .ok_or("Install polkit (pkexec) and enable a desktop authentication agent.")?;
            let commands = linux_commands(interface, bitrate, virtual_bus, create)?;
            self.job = Some(std::thread::spawn(move || {
                run_linux_batch(&pkexec, &ip, &commands)
            }));
        } else {
            if !matches!(driver, "gsusb" | "slcan") && !(cfg!(windows) && driver == "pcan") {
                return Err("Unsupported CAN driver.".into());
            }
            let executable = crate::canserver::resolve()?;
            if self.servers.contains_key(interface) {
                return Err("This interface is already started.".into());
            }
            let output = std::fs::File::create(log)
                .map_err(|e| format!("Cannot open canserver log: {e}"))?;
            let mut command =
                canserver_command(&executable.path, driver, interface, bitrate, channel);
            command
                .stdin(Stdio::null())
                .stdout(output.try_clone().map_err(|e| e.to_string())?)
                .stderr(output);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            self.servers.insert(
                interface.into(),
                ManagedServer {
                    child: command.spawn().map_err(|e| e.to_string())?,
                    _executable: executable,
                    log: log.into(),
                    #[cfg(target_os = "macos")]
                    driver: driver.into(),
                    #[cfg(target_os = "macos")]
                    device: channel.into(),
                },
            );
        }
        Ok(())
    }

    /// Report one completed operation or an unexpected server exit.
    pub fn poll(&mut self) -> Option<Result<(), String>> {
        if self.job.as_ref().is_some_and(|job| job.is_finished()) {
            return Some(
                self.job
                    .take()?
                    .join()
                    .unwrap_or_else(|_| Err("Interface operation failed unexpectedly.".into())),
            );
        }
        let mut exited = None;
        for (name, server) in &mut self.servers {
            match server.child.try_wait() {
                Ok(Some(status)) => {
                    exited = Some((
                        name.clone(),
                        format!(
                            "canserver exited ({status}). See {}. Check adapter selection, installed canserver version and driver.",
                            server.log.display()
                        ),
                    ));
                    break;
                }
                Err(error) => return Some(Err(format!("Cannot check canserver: {error}"))),
                _ => {}
            }
        }
        if let Some((name, message)) = exited {
            self.servers.remove(&name);
            return Some(Err(message));
        }
        None
    }

    pub fn stop_named(&mut self, name: &str) -> Result<(), String> {
        if let Some(managed) = self.servers.get_mut(name) {
            let server = &mut managed.child;
            #[cfg(target_os = "macos")]
            if server.try_wait().map_err(|e| e.to_string())?.is_none() {
                // Give canserver time to close the adapter and remove its sockets.
                // SAFETY: this is our own unreaped child, checked above.
                if unsafe { libc::kill(server.id() as libc::pid_t, libc::SIGINT) } == 0 {
                    for _ in 0..50 {
                        if server.try_wait().map_err(|e| e.to_string())?.is_some() {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                }
            }
            if server.try_wait().map_err(|e| e.to_string())?.is_none() {
                server.kill().map_err(|e| e.to_string())?;
            }
            server.wait().map_err(|e| e.to_string())?;
            self.servers.remove(name);
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        {
            Err("Stop this external canserver in the application that started it.".into())
        }
        #[cfg(windows)]
        {
            self.set_up(name, false, None)
        }
        #[cfg(target_os = "linux")]
        {
            validate(name, 1)?;
            if self.job.is_some() {
                return Err("An interface operation is already running.".into());
            }
            let search = std::env::var_os("PATH").unwrap_or_default();
            let ip = find_in_path("ip", &search).ok_or("Install iproute2.")?;
            let pkexec = find_in_path("pkexec", &search).ok_or("Install polkit.")?;
            let name = name.to_owned();
            self.job = Some(std::thread::spawn(move || {
                let output = Command::new(pkexec)
                    .arg("--disable-internal-agent")
                    .arg(ip)
                    .args(["link", "set", "dev", &name, "down"])
                    .output()
                    .map_err(|e| e.to_string())?;
                if output.status.success() {
                    Ok(())
                } else {
                    Err(String::from_utf8_lossy(&output.stderr).into_owned())
                }
            }));
            Ok(())
        }
    }

    #[cfg(windows)]
    pub fn set_up(&mut self, name: &str, up: bool, bitrate: Option<u32>) -> Result<(), String> {
        if bitrate.is_some_and(|rate| rate == 0 || rate > 1_000_000) {
            return Err("Bitrate must be 1–1000000 bit/s.".into());
        }
        if self.job.is_some() {
            return Err("An interface operation is already running.".into());
        }
        let name = name.to_owned();
        self.job = Some(std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?
                .block_on(async {
                    use crosscan::{protocol::*, service::ServiceClient};
                    let client = ServiceClient::connect(
                        &name,
                        Subscription {
                            receive: false,
                            ..Default::default()
                        },
                    )
                    .await
                    .map_err(|e| e.to_string())?;
                    if let Some(rate) = bitrate {
                        let configured = client
                            .request(Command::Configure {
                                bitrate: Some(rate),
                                timestamps: None,
                            })
                            .await
                            .map_err(|e| e.to_string())?;
                        if !matches!(configured, Reply::Ok | Reply::Status { .. }) {
                            return Err("Unexpected response to bitrate change.".into());
                        }
                    }
                    match client
                        .request(Command::SetUp { up })
                        .await
                        .map_err(|e| e.to_string())?
                    {
                        Reply::Ok => Ok(()),
                        Reply::Status { status }
                            if status.state
                                == if up {
                                    InterfaceState::Up
                                } else {
                                    InterfaceState::Down
                                } =>
                        {
                            Ok(())
                        }
                        Reply::Status { status } => Err(status
                            .last_error
                            .unwrap_or_else(|| format!("Interface is {:?}", status.state))),
                        _ => Err("Unexpected service reply.".into()),
                    }
                })
        }));
        Ok(())
    }
}

impl Drop for InterfaceManager {
    fn drop(&mut self) {
        for name in self.owned_names() {
            let _ = self.stop_named(&name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_uses_explicit_adapter_selectors_and_leaves_external_servers_alone() {
        for (driver, flag, selector) in [
            ("gsusb", "--device", "001:002/0"),
            ("slcan", "--channel", "/dev/cu.usbmodem1"),
        ] {
            let command =
                canserver_command(Path::new("canserver"), driver, "bench", 500_000, selector);
            assert_eq!(
                command.get_args().collect::<Vec<_>>(),
                [
                    driver,
                    "--bitrate",
                    "500000",
                    "--name",
                    "bench",
                    flag,
                    selector
                ]
            );
        }
        let mut manager = InterfaceManager::default();
        assert!(manager.stop_named("bench").is_err());
        assert!(!manager.busy() && !manager.has_servers());
    }

    #[test]
    fn plans_physical_restart_and_virtual_creation() {
        let commands = linux_commands("can0", 500_000, false, false).unwrap();
        assert_eq!(commands[0], ["link", "set", "dev", "can0", "down"]);
        assert_eq!(
            commands[1],
            [
                "link", "set", "dev", "can0", "type", "can", "bitrate", "500000"
            ]
        );
        assert_eq!(commands[2], ["link", "set", "dev", "can0", "up"]);
        assert_eq!(
            linux_commands("vcan0", 1, true, true).unwrap()[0],
            ["link", "add", "dev", "vcan0", "type", "vcan"]
        );
        assert_eq!(linux_commands("vcan0", 1, true, false).unwrap().len(), 2);
    }

    #[test]
    fn rejects_invalid_interfaces_and_rates() {
        for name in [
            "",
            "can0;reboot",
            "a b",
            "can0\nlink",
            "../../can0",
            "this_name_is_too_long",
        ] {
            assert!(linux_commands(name, 500_000, false, false).is_err());
        }
        assert!(linux_commands("can0", 0, false, false).is_err());
        assert!(linux_commands("can0", 1_000_001, false, false).is_err());
        assert!(linux_commands("can0", 500_000, false, true).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn authorizes_all_start_commands_in_one_batch() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir().unwrap();
        let pkexec = directory.path().join("pkexec");
        let ip = directory.path().join("ip with spaces");
        fs::write(
            &pkexec,
            r#"#!/bin/sh
set -euC
printf '%s\n' "$@" > "${0%/*}/arguments"
cat > "${0%/*}/batch"
if [ -f "${0%/*}/fail" ]; then
    echo 'Cannot find device' >&2
    exit 1
fi
"#,
        )
        .unwrap();
        fs::set_permissions(&pkexec, fs::Permissions::from_mode(0o755)).unwrap();

        let commands = linux_commands("can0", 500_000, false, false).unwrap();
        run_linux_batch(&pkexec, &ip, &commands).unwrap();
        assert_eq!(
            fs::read_to_string(directory.path().join("arguments")).unwrap(),
            format!("--disable-internal-agent\n{}\n-batch\n-\n", ip.display())
        );
        assert_eq!(
            fs::read_to_string(directory.path().join("batch")).unwrap(),
            "link set dev can0 down\nlink set dev can0 type can bitrate 500000\nlink set dev can0 up\n"
        );

        fs::remove_file(directory.path().join("arguments")).unwrap();
        fs::remove_file(directory.path().join("batch")).unwrap();
        fs::write(directory.path().join("fail"), "").unwrap();
        let error = run_linux_batch(&pkexec, &ip, &commands).unwrap_err();
        assert!(error.contains("Cannot find device"), "{error}");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn external_service_stops_and_resumes_over_the_same_pipe_name() {
        use crosscan::protocol::*;
        use std::time::Duration;
        use tokio::net::windows::named_pipe::ServerOptions;

        let name = format!("cv_external_{}", std::process::id());
        let mut manager = InterfaceManager::default();
        let mut status = Status {
            name: name.clone(),
            driver: "gsusb".into(),
            device: "virtual/0".into(),
            bitrate: 500_000,
            desired_up: true,
            state: InterfaceState::Up,
            bus_state: BusState::ErrorActive,
            timestamps: true,
            capabilities: Capabilities::default(),
            counters: Counters::default(),
            active_clients: 1,
            last_error: None,
            last_rx_timestamp_us: None,
            hardware_rx_error_counter: None,
            hardware_tx_error_counter: None,
        };
        tokio::time::timeout(Duration::from_secs(10), async {
            for up in [false, true] {
                let mut pipe = ServerOptions::new()
                    .first_pipe_instance(true)
                    .create(pipe_name(&name).unwrap())
                    .unwrap();
                if up {
                    manager.set_up(&name, true, Some(250_000)).unwrap();
                } else {
                    manager.stop_named(&name).unwrap();
                }
                assert!(manager.busy());
                assert!(!manager.owns(&name));
                pipe.connect().await.unwrap();
                let mut configured = false;
                loop {
                    let request: Request = read_message(&mut pipe).await.unwrap();
                    let reply = match request.command {
                        Command::Hello { subscription } => {
                            assert!(!subscription.receive);
                            Reply::Hello {
                                client_id: 1,
                                status: status.clone(),
                            }
                        }
                        Command::Configure {
                            bitrate,
                            timestamps,
                        } => {
                            assert!(up && !configured);
                            assert_eq!((bitrate, timestamps), (Some(250_000), None));
                            status.bitrate = 250_000;
                            configured = true;
                            Reply::Ok
                        }
                        Command::SetUp { up: requested } => {
                            assert_eq!(requested, up);
                            assert_eq!(configured, up);
                            status.desired_up = up;
                            status.state = if up {
                                InterfaceState::Up
                            } else {
                                InterfaceState::Down
                            };
                            Reply::Status {
                                status: status.clone(),
                            }
                        }
                        command => panic!("Unexpected command: {command:?}"),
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
                    if status.desired_up == up {
                        break;
                    }
                }
                loop {
                    if let Some(result) = manager.poll() {
                        result.unwrap();
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                assert!(!manager.busy());
            }
        })
        .await
        .unwrap();
        assert_eq!(status.bitrate, 250_000);
    }
}
