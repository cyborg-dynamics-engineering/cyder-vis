# CyderVis release notes

## v0.3.1

- Choose **Try dashboard example** to start a continuous vehicle demonstration. Switch the drive, lights, pump and fan to see their effect on current, battery voltage, motor speed, temperature and GPS position.
- Check **Interface** to see whether the demonstration is running or paused. Choose **Stop demonstration** to clear the sample readings before connecting an adapter. Pausing the view keeps the connection controls disabled.
- Use **Open snapshot** for the fixed 12-second motion exercise. The web app also identifies gs_usb as its supported driver and directs users to the desktop app for other drivers.

## v0.3.0

- Open the web app from the CyderVis website. Use the same seven tabs, split views, dashboard controls, filters, transmit rows and DBC editor as on desktop. Inspect local candump logs and download a project for desktop use.
- Connect an SH-C31A directly in Chrome or Edge over WebUSB. Receive and transmit Classical CAN, decode signals and save a candump log without installing CyderVis. USB permissions and a free device interface are required.
- Run `cydervis web --open` to use the full desktop workspace in a private browser tab. Monitor and record live CAN with the drivers on your computer.
- Enable TX on the selected bus to send once or at a fixed interval. Cyclic transmission stays enabled when you switch tabs or minimise the window. Browser timers can slow direct USB sends in the background. Stop All TX, closing or reloading the page, or disconnecting disarms transmission.
- On Linux, simultaneous SocketCAN queries now use separate netlink ports.

## v0.2.1

- Run CyderVis on Apple Silicon and Intel Macs with one universal app. The Mac app is ad-hoc signed and has no Apple notarization.
- The Mac app and both Windows downloads include `canserver`. Choose an adapter and start it in CyderVis without installing Cyder CAN Utils separately. The Mac helper fixes first-frame loss when reopening gs_usb adapters.
- Developers can still point `CYDERVIS_CANSERVER` at an external executable. CyderVis checks the selected version locally and warns about incompatible overrides.
- On Linux, starting a CAN interface now requires only one authorization prompt.

## v0.2.0

- Install CyderVis on Windows or Ubuntu, or use a portable build.
- Open projects and workspaces directly from your file manager. Windows Setup adds a Start menu entry and offers a desktop shortcut. The Linux package integrates with the applications menu.
- Create multiple dashboards, arrange live charts, gauges and text, and switch layouts without losing signal history.
- Save labelled filters and select different combinations in Trace and Receive. Move both buses, DBC files and interface presets in one workspace.
- Try the included offline dashboard without a CAN adapter. Explore the illustrated manual and downloadable two-bus example.
- The old IMU inspector has been retired. Existing dashboard signals remain available through the DBC. Back up older projects before saving.
- Portable copies and per-user Windows installations can verify signed updates. Use the package manager to upgrade the Linux package.

## v0.1.1

- CyderVis runs as a native Rust and egui desktop app on Windows and Linux.
- Choose Try dashboard example to explore a simulated 12-second capture offline. Start with `cydervis --demo`, pass a `.cydervis` project path or use `--help` to see the available commands.
- Build a dashboard with charts, values, gauges, bars, indicators and text. Overlay signals on one axis or stack rows with independent scales. Pause, zoom and pan each chart separately.
- Use the menu beside the dashboard name to create, duplicate, rename or switch dashboards. Each sheet keeps its own widgets and grid.
- Save labelled filters, drag them into order and tick any combination in Trace or Receive. Each tab has its own selection.
- Export a `.cyderworkspace` file with dashboards, filters, interface presets, transmit drafts and the linked DBC files for both buses. Loading a workspace leaves connections and sends inactive.
- Split tabs to keep Dashboard visible above Receive or Trace. Save the layout, database references, watchlists, recording settings and disarmed transmit templates in a bench project. Older saved plots open as charts.
- Follow a sample from the timeline to its frame, inspect changing bytes and test a raw bit field before adding it to a DBC.
- Monitor two buses, record both channels to one MF4 and choose the transmit target explicitly. Stop All TX disarms cyclic rows and cancels queued sends.
- Monitor message deadlines, bus health and dropped frames. Save raw or decoded CSV and MF4 files and capture the seconds around a missed heartbeat, threshold crossing or bus state change.
- Inspect classic CAN and CAN FD together on compatible Linux SocketCAN links. FD transmission requires explicit arming for each frame.
- Open MF4 and candump logs offline, replay events, export an interval or compare two firmware runs. Record on Linux without a display.
- Use the main menu for the DBC editor and MF4 viewer. Select ? for diagnostics and offline licences, or click the version number for release notes and signed portable updates.
