# CyderVis release notes

## v0.1.1

- CyderVis runs as a native Rust and egui desktop app on Windows and Linux.
- Choose Try dashboard example to explore a simulated 12-second capture offline. Start with `cydervis --demo`, pass a `.cydervis` project path or use `--help` to see the available commands.
- Build a dashboard with charts, values, gauges, bars, indicators and text. Overlay signals on one axis or stack rows with independent scales. Pause, zoom and pan each chart separately.
- Split tabs to keep Dashboard visible above Receive or Trace. Save the layout, database references, watchlists, recording settings and disarmed transmit templates in a bench project. Older saved plots open as charts.
- Follow a sample from the timeline to its frame, inspect changing bytes and test a raw bit field before adding it to a DBC.
- Monitor two buses, record both channels to one MF4 and choose the transmit target explicitly. Stop All TX disarms cyclic rows and cancels queued sends.
- Monitor message deadlines, bus health and dropped frames. Save raw or decoded CSV and MF4 files and capture the seconds around a missed heartbeat, threshold crossing or bus state change.
- Inspect classic CAN and CAN FD together on compatible Linux SocketCAN links. FD transmission requires explicit arming for each frame.
- Open MF4 and candump logs offline, replay events, export an interval or compare two firmware runs. Record on Linux without a display.
- Use the main menu for the DBC editor and MF4 viewer. Select ? for diagnostics and offline licences, or click the version number for release notes and signed portable updates.
