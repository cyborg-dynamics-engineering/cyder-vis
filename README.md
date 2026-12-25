<p align="center">
  <img src="assets/icon.png" width="96" height="96" alt="CyderVis" />
</p>

<h1 align="center">CyderVis</h1>

<p align="center">
  <strong>Open-source CAN dashboards, recording and diagnostics for Windows and Linux.</strong><br />
  Plot live signals, capture a fault and inspect the frames around it.
</p>

<p align="center">
  <a href="#get-cydervis">Get CyderVis</a> ·
  <a href="#first-dashboard">First dashboard</a> ·
  <a href="docs/src/cydervis_user_guide.md">User guide</a> ·
  <a href="CHANGELOG.md">Release notes</a> ·
  <a href="https://github.com/cyborg-dynamics-engineering/cyder-vis/issues/new">Report an issue</a>
</p>

<p align="center">
  <a href="#for-developers"><img src="https://img.shields.io/badge/Rust-2024-99572e?logo=rust&amp;logoColor=white" alt="Rust 2024 edition" /></a>
  <a href="examples/imu-dashboard.cydervis"><img src="https://img.shields.io/badge/sample-IMU%20dashboard-087f79" alt="Sample IMU dashboard" /></a>
  <a href="#licence"><img src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-518516" alt="MIT OR Apache-2.0" /></a>
</p>

![CyderVis dashboard with simulated pitch and roll gauges, stacked motion charts, vertical acceleration, Gyro Z and a roll indicator.](docs/src/images/cydervis_dashboard.png)

## First dashboard

Keep [imu-dashboard.cydervis](examples/imu-dashboard.cydervis) and [imu.dbc](examples/imu.dbc) in the same folder. You can try the layout without a CAN adapter.

1. While disconnected, choose **Main menu → Open project…**, select the dashboard and confirm **Open**.
2. On **Attitude & angular velocity**, choose **Edit** and change **Time span** from 12 to 5 seconds. Pitch and roll share the upper scale. The three gyro signals use a separate scale below.
3. Select **Done**, then right-click the **Receive** tab and choose **Split below** to see the source frames beneath the dashboard. Use **Main menu → Save project as…** to keep your own copy.

The screenshot uses simulated traffic. Opening the project restores the layout offline with transmission disarmed. [Try it on a virtual CAN bus](docs/src/index.md#try-the-dashboard-on-linux) or [inspect a recorded IMU exchange](docs/src/cydervis_user_guide.md#inspecting-a-cyder-imu).

## Get CyderVis

Look for a portable build on [GitHub Releases](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases). If the release predates dashboards, [build this checkout](#for-developers) to use the features shown here.

| Platform | Portable filename ending | Live CAN |
| --- | --- | --- |
| [Windows](docs/src/getting_started_windows.md) | `windows-x86_64.exe` | Use a protocol v1 `canserver` for classic CAN. |
| [Linux](docs/src/getting_started_linux.md) | `linux-x86_64` | Use SocketCAN for classic CAN, virtual buses and [CAN FD on compatible links](docs/src/cydervis_user_guide.md#can-fd). |

The adjacent `.sig` files are detached signatures. Click the version number in CyderVis for [release notes and update controls](docs/src/cydervis_user_guide.md#updating-cydervis). Signed portable builds check at startup and daily. You choose when to install and restart.

## Features

- **[Dashboards](docs/src/cydervis_user_guide.md#dashboard)** — Arrange gauges, values, bars, indicators and charts on a grid. Overlay signals, stack axes and use the timeline to find a sample in **Trace**.
- **[DBC tools](docs/src/cydervis_user_guide.md#using-several-databases)** — Edit signal definitions, resolve conflicting IDs by bus and [test a raw bit field](docs/src/cydervis_user_guide.md#investigating-a-raw-field) before saving it as a signal.
- **[Two buses](docs/src/cydervis_user_guide.md#following-a-gateway-across-two-can-buses)** — Follow traffic on both sides of a gateway, monitor [missing heartbeats](docs/src/cydervis_user_guide.md#monitoring-message-timing) and record both channels in one MF4.
- **[Recording](docs/src/cydervis_user_guide.md#recording-csv-or-mf4)** — Save raw frames or decoded values to CSV or MF4. Keep the seconds before and after a fault with [triggered recording](docs/src/cydervis_user_guide.md#triggered-recording).
- **[Offline analysis](docs/src/cydervis_user_guide.md#viewing-a-saved-mf4-capture-or-candump-log)** — Open MF4 or candump logs without an adapter. Measure intervals, export a slice or [compare firmware runs](docs/src/cydervis_user_guide.md#comparing-firmware-runs).
- **[Transmission](docs/src/cydervis_user_guide.md#transmitting-frames)** — Send raw or DBC messages once or cyclically. Choose the target explicitly in two-bus mode. CAN FD transmission requires a separately armed one-shot.

> [!WARNING]
> Transmitted frames can change how connected equipment behaves. Use a virtual interface or an isolated bench you have permission to operate. **Pause view** freezes the display while acquisition, recording and cyclic sends continue. Use **Stop All TX** to disarm sends. A write already in progress can still finish.

## For developers

Install [stable Rust](https://rustup.rs/), [Git LFS](https://git-lfs.com/) and the build tools for [Windows](docs/src/getting_started_windows.md#build-and-launch) or [Linux](docs/src/getting_started_linux.md#build-and-launch). Run these commands from the checkout containing [Cargo.toml](Cargo.toml) and the dashboard example.

```sh
git lfs pull
cargo run --release --locked
```

- **Desktop** — The [egui and eframe app](src/app.rs) uses Glow. Run `cargo run --locked` or `just run` for development. Set `CYDERVIS_TITLEBAR=system` to use the system window frame.
- **Release builds** — Run [Build CyderVis for release](https://github.com/cyborg-dynamics-engineering/cyder-vis/actions/workflows/build-release.yml) to download [portable Windows and Linux builds](docs/desktop-releases.md#download-a-portable-build) without publishing a release.
- **Command line** — [Record on Linux without a display](docs/src/cydervis_user_guide.md#recording-on-linux-without-a-display) or [compare two captures](docs/src/cydervis_user_guide.md#comparing-firmware-runs) from a script.
- **Contributing** — Read [CONTRIBUTING.md](CONTRIBUTING.md) for the source layout, checks and instructions for building the manual. See [validation](tests/README.md) and [signed desktop releases](docs/desktop-releases.md).

## Support

Read the [published manual](https://cyborg-dynamics-engineering.github.io/cyder-vis/) or use [GitHub Issues](https://github.com/cyborg-dynamics-engineering/cyder-vis/issues) for questions and bugs. **Report an issue** opens the issue form from the title bar or the main menu. Choose **? → Copy diagnostic information** to include your version and platform. Follow [SECURITY.md](SECURITY.md) for private vulnerability reports.

## Measurement limits

The [live timeline](docs/src/cydervis_user_guide.md#inspect-history) retains high and low samples in 10 ms intervals. Short changes can be hard to see. For a timing investigation, record raw frames, check the [capture summary](docs/src/cydervis_user_guide.md#bus-health-and-capture-integrity) for losses and verify which clock supplied the timestamps. Two interfaces can have independent clocks.

## Disclaimer

**Do not rely on CyderVis as a safety interlock or emergency stop.** CAN transmissions can affect connected equipment. Verify the target bus, CAN ID and payload before sending. Independently check decoded signals, timestamps and capture completeness before making safety-critical decisions.

CyderVis is provided “as is”. To the extent permitted by applicable law and the [licence](#licence) you choose, the copyright holders and contributors disclaim warranties and liability for loss or damage arising from using CyderVis or relying on its outputs. This notice preserves any rights and remedies that cannot legally be excluded.

## Licence

CyderVis is available under your choice of the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE).

Third-party material retains its own terms. See [ATTRIBUTION.md](ATTRIBUTION.md) and [NOTICE](NOTICE). Select **?** to read the project, font and library licences offline.
