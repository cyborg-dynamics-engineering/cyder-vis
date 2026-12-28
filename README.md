<p align="center">
  <img src="assets/icon.png" width="96" height="96" alt="CyderVis" />
</p>

<h1 align="center">CyderVis</h1>

<p align="center">
  <strong>Open-source CAN dashboards, recording and diagnostics for Windows, macOS and Linux.</strong><br />
  Plot live signals, capture a fault and inspect the frames around it.
</p>

<p align="center">
  <a href="https://app.cydervis.com/">Open web app</a> ·
  <a href="#get-cydervis">Get CyderVis</a> ·
  <a href="#first-dashboard">First dashboard</a> ·
  <a href="docs/src/tabs.md">Tabs and controls</a> ·
  <a href="docs/src/guided-examples.md">Guided examples</a> ·
  <a href="docs/src/cydervis_user_guide.md">User guide</a> ·
  <a href="CHANGELOG.md">Release notes</a> ·
  <a href="https://github.com/cyborg-dynamics-engineering/cyder-vis/issues/new">Report an issue</a>
</p>

<p align="center">
  <a href="#for-developers"><img src="https://img.shields.io/badge/Rust-2024-99572e?logo=rust&amp;logoColor=white" alt="Rust 2024 edition" /></a>
  <a href="examples/imu-dashboard.cydervis"><img src="https://img.shields.io/badge/sample-motion%20dashboard-087f79" alt="Sample motion dashboard" /></a>
  <a href="#licence"><img src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-518516" alt="MIT OR Apache-2.0" /></a>
</p>

![CyderVis connects to a virtual CAN bus in Interface, then shows live simulated traffic in Dashboard, Receive, Timing, Transmit, DBC and Trace.](assets/cydervis-tour.gif)

## First dashboard

[**Try the live vehicle demo**](https://app.cydervis.com/?demo) without an adapter. From source, choose **Try dashboard example** or run `cydervis --demo`.

1. Switch the pump and lights on and off. Watch the current change. Turn off **Drive** and watch the motor slow and the GPS marker stop.
2. Choose **Motion** in the dashboard menu. Choose **Edit** on **Attitude & angular velocity**, set **Time span** to **5 seconds**, then choose **Done**. Only this chart changes. Pitch and roll share the upper scale. The three gyro signals share the lower one.
3. Right-click **Receive → Split below** to keep the source frames in view. Use **Main menu → Save project as…** to keep your layout.
4. On **Interface**, select **Stop demonstration** before connecting an adapter. USB stays disabled while the demonstration is running or paused.

[Follow a pitch peak into Trace](docs/src/guided-examples.md#measure-two-pitch-peaks), [try a virtual CAN bus](docs/src/index.md#try-the-dashboard-on-linux) or [rehearse a recording](examples/README.md#rehearse-a-recording). Opening an example project by itself restores the layout and leaves transmission disarmed. The samples come from **Try dashboard example**.

## Get CyderVis

[CyderVis v0.3.1](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/tag/v0.3.1) runs offline without a CAN adapter.

| Platform | Installer | Optional portable download |
| --- | --- | --- |
| [Windows x86-64](docs/src/getting_started_windows.md) | [Windows Setup](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.3.1/cydervis-0.3.1-windows-x86_64-setup.exe) | [Standalone EXE](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.3.1/cydervis-0.3.1-windows-x86_64.exe) |
| [Linux x86-64](docs/src/getting_started_linux.md) | [Debian package](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.3.1/cydervis-0.3.1-linux-x86_64.deb) | [Standalone binary](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.3.1/cydervis-0.3.1-linux-x86_64) |
| [macOS Apple Silicon and Intel](docs/src/getting_started_macos.md) | [Universal app ZIP](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.3.1/cydervis-0.3.1-macos-universal.zip) | — |

**macOS** — Extract the ZIP and move **CyderVis.app** to Applications. The app is ad-hoc signed and has no Apple notarization.

The Mac app, Windows installer and Windows portable executable include `canserver` for live classic CAN. No separate Cyder CAN Utils installation is required. Hardware-specific drivers may still be needed.

See the [installation guide](INSTALL.md) for verification, system requirements and removal. Linux uses SocketCAN, including [CAN FD on compatible links](docs/src/can-fd.md#can-fd).

Click the version number for [release notes and update controls](docs/src/updates.md#updating-cydervis). Use APT to upgrade the Debian package.

## Features

- **[Dashboards](docs/src/dashboard.md#keep-two-layouts-for-one-bus)** — Create, duplicate and switch named layouts on the same bus. Overlay signals, stack axes and use the timeline to find a sample in **Trace**.
- **[Saved filters](docs/src/guided-examples.md#filter-two-views-independently)** — Save and reorder labelled expressions. Choose separate combinations for Receive and Trace.
- **[Workspaces](docs/src/workspace.md#choose-what-to-save)** — Carry both bus setups, dashboards, filters and linked DBCs in one file. [Try the offline two-bus example](docs/src/guided-examples.md#reopen-a-two-bus-workspace).
- **[DBC tools](docs/src/databases.md#using-several-databases)** — Edit signal definitions, resolve conflicting IDs by bus and [test a raw bit field](docs/src/trace.md#investigating-a-raw-field) before saving it as a signal.
- **[Two buses](docs/src/interfaces.md#following-a-gateway-across-two-can-buses)** — Follow traffic on both sides of a gateway, monitor [missing heartbeats](docs/src/timing.md#monitoring-message-timing) and record both channels in one MF4.
- **[Recording](docs/src/record.md#recording-csv-or-mf4)** — Save raw frames or decoded values to CSV or MF4. Keep the seconds before and after a fault with [triggered recording](docs/src/record.md#triggered-recording).
- **[Offline analysis](docs/src/viewer.md#viewing-a-saved-mf4-capture-or-candump-log)** — Open MF4 or candump logs without an adapter. Measure intervals, export a slice or [compare firmware runs](docs/src/cli.md#comparing-firmware-runs).
- **[Transmission](docs/src/transmit.md#transmitting-frames)** — Send raw or DBC messages once or cyclically. Choose the target explicitly in two-bus mode. CAN FD transmission requires a separately armed one-shot.

> [!WARNING]
> Transmitted frames can change how connected equipment behaves. Use a virtual interface or an isolated bench you have permission to operate. **Pause view** freezes the display while acquisition, recording and cyclic sends continue. Use **Stop All TX** to disarm sends. A write already in progress can still finish.

## For developers

Install [stable Rust](https://rustup.rs/), [Git LFS](https://git-lfs.com/) and the build tools for [Windows](docs/src/getting_started_windows.md#build-and-launch), [macOS](docs/src/getting_started_macos.md#build-and-launch) or [Linux](docs/src/getting_started_linux.md#build-and-launch). From the checkout containing [Cargo.toml](Cargo.toml), launch the offline dashboard.

```sh
git lfs pull
cargo run --release --locked -- --demo
```

- **Desktop** — The [egui and eframe app](src/app.rs) uses Glow. Run `cargo run --locked` or `just run` for development. Set `CYDERVIS_TITLEBAR=system` to use the system window frame.
- **Web** — [Open the web app](https://app.cydervis.com/) for dashboards, files or live Classical CAN. Use **Interface → Connect USB…** with an SH-C31A in Chrome or Edge. [Check USB access](docs/src/cli.md#connect-to-a-live-bus) and the bitrate first. For SocketCAN, other native drivers or the full desktop workspace in a browser, run `cydervis web --open`. Both modes start with application transmission disabled.
- **Release builds** — Run [Build CyderVis for release](https://github.com/cyborg-dynamics-engineering/cyder-vis/actions/workflows/build-release.yml) to download [Windows, macOS and Linux builds](RELEASING.md#download-a-portable-build) without publishing a release.
- **Command line** — [Record on Linux or macOS without a display](docs/src/cli.md#recording-on-linux-without-a-display) or [compare two captures](docs/src/cli.md#comparing-firmware-runs) from a script.
- **Contributing** — Read [CONTRIBUTING.md](CONTRIBUTING.md) for the source layout, checks and instructions for building the manual. See [validation](tests/README.md) and [signed desktop releases](RELEASING.md).

## Support

See [troubleshooting and support](SUPPORT.md), read the [published manual](https://cyborg-dynamics-engineering.github.io/cyder-vis/) or use [GitHub Issues](https://github.com/cyborg-dynamics-engineering/cyder-vis/issues) for questions and bugs. **Report an issue** opens the issue form from the title bar or the main menu. Choose **? → Copy diagnostic information** to include your version and platform. Follow [SECURITY.md](SECURITY.md) for private vulnerability reports.

## Measurement limits

The [live timeline](docs/src/dashboard.md#inspect-history) retains high and low samples in 10 ms intervals. Short changes can be hard to see. For a timing investigation, record raw frames, check the [capture summary](docs/src/timing.md#bus-health-and-capture-integrity) for losses and verify which clock supplied the timestamps. Two interfaces can have independent clocks.

## Disclaimer

**Do not rely on CyderVis as a safety interlock or emergency stop.** CAN transmissions can affect connected equipment. Verify the target bus, CAN ID and payload before sending. Independently check decoded signals, timestamps and capture completeness before making safety-critical decisions.

CyderVis is provided “as is”. To the extent permitted by applicable law and the [licence](#licence) you choose, the copyright holders and contributors disclaim warranties and liability for loss or damage arising from using CyderVis or relying on its outputs. This notice preserves any rights and remedies that cannot legally be excluded.

## Licence

CyderVis is available under your choice of the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE).

Third-party material retains its own terms. See [ATTRIBUTION.md](ATTRIBUTION.md) and [NOTICE](NOTICE). Select **?** to read the project, font and library licences offline.
