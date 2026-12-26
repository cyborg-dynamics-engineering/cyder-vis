# CyderVis on macOS

The desktop runs on Apple Silicon and Intel Macs. You can explore the example dashboard, edit databases and review recordings offline. For live classic CAN, install [Cyder CAN Utils v0.2.2](https://github.com/cyborg-dynamics-engineering/cyder-can-utils/releases/tag/v0.2.2).

## Install CyderVis

Download the [universal Mac app](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.2.1/cydervis-0.2.1-macos-universal.zip), extract it and move **CyderVis.app** to Applications. The app is ad-hoc signed and has no Apple notarization. If macOS blocks the download, you can build from source below. To update, close the app and replace the whole bundle.

## Build and launch

Install Xcode Command Line Tools, [stable Rust](https://rustup.rs/) and [Git LFS](https://git-lfs.com/). From the CyderVis checkout, fetch the icons and launch the example on your Mac.

```sh
git lfs pull
cargo run --release --locked -- --demo
```

For a Finder app, install both Rust targets and build a universal ZIP.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash packaging/macos.sh
```

Double-click the ZIP in `dist` and move **CyderVis.app** to Applications. The script signs the local app with an ad-hoc signature.

## Connect to CAN

1. Install the separate Cyder CAN Utils v0.2.2 PKG for your Mac. Open a new Terminal window and check `canserver --version`. For a USB adapter with candleLight firmware, check `canserver gsusb --list-adapters`.
2. Choose **Interface → Add interface…**. Select **gsusb** for a compatible USB interface or **slcan** for a serial adapter such as `/dev/cu.usbmodem1234`. Refresh after plugging in a device.
3. Select your adapter, match the bus bitrate and choose **Start**. Choose **Connect** on the running row. Open **Receive** or **Trace** to inspect traffic. Only transmit on an authorised, isolated bench.
4. **Disconnect** leaves the server running. **Stop** closes a server started by CyderVis. CyderVis also closes those servers on exit. Rows marked **External** stay under the control of the app or Terminal that started them.

CyderVis uses CrossCAN v0.2.0 to connect to channels provided by the separately installed `canserver`. It looks for the executable on PATH, in `/Library/CyderCANUtils/bin` and in Cargo's bin directory. Set `CYDERVIS_CANSERVER` to an executable path to override the search when launching from Terminal. The macOS client supports classic CAN. CAN FD, PCAN and controller drop counters are unavailable through this connection.

## Record from Terminal

If you already run a server, use its channel name. Otherwise, on a bench with one gs_usb adapter at 500 kbit/s, run the following command in one Terminal window.

```sh
canserver gsusb --name can0 --bitrate 500000
```

Use the same macOS user for both processes. Running channels appear automatically in the app. For a receive-only recording, run the following from the checkout in another Terminal window.

```sh
/Applications/CyderVis.app/Contents/MacOS/cydervis record \
  --interface can0 --project examples/imu-dashboard.cydervis \
  --output ./captures --duration-seconds 30
```

Channel names accept 1–40 ASCII letters, digits, hyphens or underscores and ignore case. Press Control-C to finish a recording early. See [recording options](cli.md) for rotation and quotas. If an adapter fails to start, check the server log in `~/Library/Application Support/CyderVis`.
