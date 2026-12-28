# Record and compare from the command line

## Choose a command

Run these commands from a terminal with CyderVis on your path, or substitute the path to the executable. A path containing spaces needs quotes. In PowerShell, pipe the Windows desktop executable to `Out-String` to capture its output, for example `.\cydervis.exe --help | Out-String`.

| Command | Result |
| --- | --- |
| `cydervis --demo` | Open a [simulated motion snapshot](index.md#open-your-first-dashboard) in the desktop app. |
| `cydervis web` | [Run the web app](#run-the-web-app) on the computer connected to the CAN adapter. |
| `cydervis bench.cydervis` | Open a saved project offline. |
| `cydervis bench.cyderworkspace` | Load a [workspace](workspace.md#transfer-a-workspace) with embedded DBCs and interface settings. Both buses stay disconnected. |
| `cydervis --version` | Print the release version. |
| `cydervis --help`, `cydervis web --help`, `cydervis record --help`, `cydervis compare --help` | Show usage for the selected command. |

The [example files and exercises](https://github.com/cyborg-dynamics-engineering/cyder-vis/tree/main/examples) include a project, a DBC and a synthetic candump log. Use them to rehearse recording or comparison before a field test.

## Run the web app

[Open the web app](https://cyborg-dynamics-engineering.github.io/cyder-vis/app/) to explore the motion dashboard without installing CyderVis. **Open files** accepts a compact candump log, an optional DBC and a single-database `.cydervis` dashboard. Drop them together or open the log first. Use the channel selector for multi-bus logs. Files stay in the browser. The limits are 16 MiB per file and 100,000 frames. Use the local app for larger logs, MF4 and live CAN.

**Save dashboard** downloads a new project with the dashboard layout. Keep it beside the matching DBC. For the example, download [imu.dbc](https://cyborg-dynamics-engineering.github.io/cyder-vis/app/imu.dbc). Saved layouts exclude recordings, connection settings and transmit drafts.

### Connect to a live bus

On the computer with the adapter, run `cydervis web --open` to open the private tab automatically. **Live CAN** in the public app shows commands for each operating system. From a source checkout, run the following command.

```sh
cargo run --locked -- web --open
```

Omit `--open` to print the private link without launching a browser. In PowerShell, use `.\cydervis.exe web | Out-String -Stream` to see the launch link. Add `--port 0` to pick a free port if 8080 is busy. Add `--demo` to start with the simulated IMU dashboard and its DBC.

1. If the private tab did not open automatically, open the **full private link** from the terminal in one browser tab on the same computer. Use a browser with WebGL 2 and Web Locks. Keep the link private. It grants control of this CyderVis session, including CAN transmission, local files and interface settings.
2. Choose **Interface**. If the adapter is stopped, choose **Add interface…**, select the device and the bitrate used on the bus, then choose **Start**. Approve any operating system prompt on the host.
3. Choose **Connect** on the running interface. Check **Receive** for the latest values and **Trace** for individual arrivals. Load the matching DBC to decode signals. You can also [test with a virtual pair on Linux](index.md#try-the-dashboard-on-linux).
4. To [send frames](transmit.md#transmitting-from-the-browser) on an authorised bench, open **Transmit**, verify the adapter and choose **Enable TX**. Check the ID, data and cycle before choosing **Send**.
5. **Cyclic sends continue if you switch browser tabs or minimise the window.** Use **Stop All TX**, stop recording and choose **Disconnect** when finished. Use Ctrl+C in the terminal to stop the server. Closing the tab disarms TX. After 30 seconds without a browser connection or updates, CyderVis disconnects both buses. The interfaces themselves stay up.

CyderVis runs the same egui workspace and [CAN drivers](interfaces.md#interface-controls) locally. Linux uses SocketCAN. Windows and macOS use canserver for live classic CAN. The browser sends input and renders the display over loopback. File dialogs open on the host, and recordings are written there. The server listens only on `127.0.0.1`.

**Web · RX only** means sending is disarmed. The adapter can still acknowledge frames. Configure hardware listen-only mode separately if required.

## Recording on Linux without a display

On [macOS](getting_started_macos.md#record-from-terminal), the same recorder accepts a running canserver channel in place of the Linux SocketCAN interface. It opens a read-only connection.

The recorder's `--project` option takes a `.cydervis` project. If you have a workspace, load it on the desktop, select the bus to record and [export a portable copy](workspace.md#sharing-a-bench-project) with its DBCs. Check the recording scope, output format, timing rules and triggers. **Follow filters** uses the DBC selection and applied Trace filter. The Receive filter only changes the desktop table.

Copy the project and matching databases to the device. Configure and bring up the intended SocketCAN interface locally. Use a dedicated output directory. Run the following as the recording user.

```sh
cydervis record --interface can0 --project bench.cydervis --triggers --check
cydervis record --interface can0 --project bench.cydervis --output ./field --triggers --rotate-seconds 60 --rotate-frames 100000 --quota-bytes 4000000000
```

**Check** validates the selected project and trigger rules without opening a device or creating output. The command requires an explicit local interface. It starts no desktop, network listener or transmit scheduler. It skips saved TX templates. The terminal reports the interface, recording scope, rotation, drops, disconnects and errors. Capture summaries record loss and completion. Redirect standard error to the service journal for long deployments.

Continuous recording uses the saved filters when **Follow filters** is selected. Add `--triggers` to keep raw incident windows as well. Rotation starts a new segment after the first of the frame or time limits. These examples show the defaults. Each segment is counted in received frames before filtering. The byte quota covers both recording directories. CyderVis checks it at rotation, when a trigger opens or closes, and periodically during writes. Buffered data and the final MF4 index can briefly exceed the quota. Leave disk headroom for the largest active segment and incident.

- **cydervis-continuous** holds unique segment folders. Only completed recorder-owned segments are eligible for oldest-first deletion. Move a segment elsewhere to preserve it.
- **cydervis-protected** keeps every incident and its trigger JSON. Headless mode overrides desktop incident-count rotation. When protected or unfinished data fills the quota, recording exits with a storage error. Archive those files before restarting.

Use Ctrl+C, SIGTERM or `--duration-seconds 600` for a normal stop. Wait for finalization. A nonzero exit indicates an error. After an interruption, restart with the same command. The recorder reports and preserves unfinished `.writing` segments and incomplete incidents. Keep them separately for investigation. Use `.complete` segments with a final capture summary for analysis and check the recorded loss flags.

For a local rehearsal, append `--simulate input.log` to feed an ordered candump log through a virtual interface matching `--interface`. No bus is opened. Add `--realtime` to pace the feed at the original timestamps. Simulation works on Windows, macOS and Linux.

## Comparing firmware runs

Open the new raw capture in the file viewer. Expand **Compare complete captures** and choose a reference MF4 or candump log. The comparison reads both complete files, up to two million CAN data or remote events per file. Clear display filters to navigate every finding. Keep the adjacent capture summary and trigger metadata with each source. Recorded loss, incomplete metadata, an ambiguous or missing anchor, and zero-duration overlap make the result **inconclusive**. A file with no sidecars has no independent loss accounting.

Use `can0/123` for a standard ID, `can0/00000123` for an extended ID, or `can0:1/123` to specify an MF4 bus number. With a DBC loaded, optionally set a qualified signal and rising threshold. **Compare** aligns the first matching frame or first crossing from below and shows candidate minus reference time including the file epochs. The overlap is relative to the anchor. Each excluded pair gives the time omitted before and after that overlap.

Results distinguish interface, bus, ID, format and remote frames. Missing and new IDs, longer mean cycles or worst gaps beyond the tolerance, and late starts or early stops are flagged. A nonzero maximum gap adds an absolute ceiling. Select a candidate time to inspect the next event on its timeline. For a missing ID that time is where the reference predicted the frame. **Save marked MF4…** includes the alignment event and findings with 50 ms context inside the overlap. Keep its trigger JSON alongside it. **Save JSON…** includes source group and record numbers, measurements, thresholds and times.

The same comparison runs without opening the desktop. Use new file names for outputs.

```sh
cydervis compare reference.log candidate.log --align can0/123 --tolerance-us 1000 --max-gap-us 30000 --json report.json --excerpt evidence.mf4
cydervis compare before.mf4 after.mf4 --align can0:1/123 --dbc power.dbc --signal Power.Voltage --rising 12 --json edge.json
```

Exit 0 means pass, 1 means findings, 2 means inconclusive and 3 indicates invalid input or an output error. No evidence file is produced for an inconclusive comparison. The JSON uses microseconds except for the measured offset in nanoseconds. On Windows use the JSON file and wait for the process exit code when scripting the desktop executable.
