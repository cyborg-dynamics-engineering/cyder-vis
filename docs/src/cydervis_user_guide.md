# CyderVis User Guide

## Setup
- [Getting Started on Windows](getting_started_windows.md)
- [Getting Started on Linux](getting_started_linux.md)

## Title bar

The title bar shows **Disconnected** until you connect to a CAN interface.
When connected, hover over the interface name to see the full name, bitrate
and bus load when available. Use **Disconnect** to end the connection or
**Stop recording** to finish a capture while staying connected.

- Open the three-line **Main menu** beside the app icon for **DBC settings**, file controls, **Open DBC tool…** and **MF4 viewer**.
- **Report an issue** opens the GitHub issue form in your browser. In a narrow window, look in the **Main menu**.
- Select **?** for **About CyderVis**. Use **Copy diagnostic information** to copy the version, platform and build commit when available. **Attribution**, **Fonts** and **Libraries** let you browse the credits and licences offline.

To use the operating system's window frame, set `CYDERVIS_TITLEBAR=system` before launching CyderVis.

## Updating CyderVis

Click the version number at the top right to open **CyderVis updates**.
The running version's release notes are available offline. For a fresh check,
click **Check now** or choose **Main menu → Check for updates…**.

Signed portable builds check GitHub at startup and daily while open. The
version button highlights when a newer stable release is available. Clear
**Check for updates automatically** to use manual checks only.

1. Review the release notes. **Remind me later** hides the alert for three days. **Skip this version** hides it until a newer version arrives.
2. Choose **Update now** to download the matching executable. CyderVis verifies its signature before replacing the installed copy. If this option is unavailable, use **View release on GitHub** or your usual installation method.
3. Choose **Restart now** or reopen CyderVis later. First stop recording, disconnect, finish MF4 and interface operations, and save or discard DBC edits. On Windows, stop any CAN servers started by CyderVis. Restarting clears receive history and unsaved transmit rows.

Source builds without a release key and managed installations support manual
checks. Administrators can set `CYDERVIS_MANAGED=1` before launch to disable
background checks and in-app installation.

## Sharing a bench project

1. Load a DBC and set up the view, plots and recording options. Under **DBC → Message watchlists**, save the current message filter under a name. Add the raw or DBC transmit rows a colleague will need, including signal values and cycle times.
2. Choose **Save project as…** in the main menu. The version 1 `.cydervis` file stores relative DBC paths, version and a content fingerprint, watchlists and current selection, dashboard widgets and chart time spans, display formats, tab groups, window size and divider, recording scope and filters, heartbeat expectations, trigger settings and transmit templates.
3. For another workstation choose **Export portable copy**. Tick each DBC you want to share and choose a new folder. Send the project and the selected files together. An unchecked DBC remains a reference by file name. The export copies no captures or unrelated files. Local adapter identities, nicknames, interface prefixes and the recording folder stay on your machine. Candump rules apply to the interface explicitly chosen on the destination.
4. Disconnect, choose **Open project…** and confirm replacing the current offline view and drafts. Opening never selects or connects an adapter. Recording, triggers and every send start inactive. Inspect the restored settings and deliberately choose an interface on this computer, even if a local adapter has the same nickname.

If a linked file is missing, invalid or changed, CyderVis opens the DBC tab with a warning. It disables the saved DBC transmit rows and skips dependent plots, signal thresholds and watchlists. Choose **Relink DBC and reopen…** for the original definitions. To use revised definitions, review them and recreate the affected rows. Changing Windows and Linux line endings alone leaves the fingerprint unchanged. Malformed or unsupported projects leave the current session intact.

## Working with separate windows

The DBC editor, MF4 viewer, interface setup, message filters, DBC message
picker and Float32 calculator open in their own desktop windows. You can
move them to another monitor or switch tabs in CyderVis while they stay open.
Select a tool again to return to the same window.

Use the window's close button or **Escape** to dismiss a tool. Closing a
filter leaves the current selection unchanged. The DBC editor asks before
discarding unsaved changes, including when you close CyderVis.

## Connect and Receive Data in CyderVis

1. Open the **Interface** tab to see running CAN interfaces, their configured bitrate and estimated bus loading.
2. If your device is not running, choose **Add interface…**, select its adapter and bitrate, then click **Start** in the new window.
3. Click **Connect** on its row to begin receiving frames. By default, use **Disconnect** before selecting another interface.

If other devices are active on the bus, incoming CAN frames will begin streaming into CyderVis and appear in the viewing table.

### Following a gateway across two CAN buses

Choose **Interface → Enable two buses**. Select either bus button and connect a different adapter on each. You can assign both DBCs in a project first, or load each DBC while its slot is selected. Later DBC edits affect only the focused slot. The receive table, history, filters, timing, plots, triggers and recording controls follow that slot. Both receivers keep running. Hover a bus for health counters. To return to **Single bus**, stop any joint recording, disconnect the unwanted adapter and select the slot to keep. The other slot's session is discarded.

**Record both…** creates one raw MF4 with stable channels 1 and 2, including frames hidden by filters. It can run alongside per-interface recordings. Disconnecting a device leaves the other receiver running. Reconnect the same adapter to resume its channel. Keep the adjacent `.trigger.json` for drop and reconnect markers. The first event after reconnect also carries a clock restart flag. Choose **Stop joint recording**, then **View both maps** and open the raw file. This uses the current DBC snapshots by numbered channel. Check the assignments against the capture before decoding. Use structured CSV to retain the interface, channel and ID format on every row.

Each clock's first sample is aligned independently to its arrival on the host. Later samples preserve source intervals. The signed µs values show the difference between aligned timestamps and host arrival, including queue delay and drift. **Cross-bus timing is uncalibrated.** Verify gateway latency with a shared hardware clock.

Entering two-bus mode or switching focus stops all sends. Choose **Select bus … for TX**, check the adapter name, then explicitly start sends on that bus. Stop All TX, loss of the target and reconnection clear the selection. CyderVis never forwards frames between the two interfaces.

Disconnecting freezes the last received values. The screenshots in this guide use simulated IMU frames.

## Arrange tabs

**Receive** and **Timing** open in the same row as the other tabs. To see two views at once, drag a tab down into the workspace and release when **Split below** appears. You can also right-click a tab and choose **Split below**.

Drag the divider to resize the two panes. Drop more tabs anywhere in the other pane to move them into that group. For example, keep **Dashboard** above while switching between **Receive** and **Trace** below. Each group shows one view at a time. Choose **Merge tabs** or move the last tab out of a group to return to one pane.

![CyderVis Streaming](images/cydervis_streaming.png)

---

## Adjust Display Options

Choose **Display** or right-click any heading in the receive table to change **CAN ID**
(hexadecimal or decimal), **Data** (hexadecimal or decimal), or
**Time** (frequency in Hz or period in ms). The menu marks the current
selection and changes apply immediately. Right-click a row to clear its ID or use **Clear all** to reset the table.

---

## Load a `.dbc` File to Decode Frames

A **DBC file** defines how to decode CAN frames into human-readable signals.
You can learn more about the DBC format here:
<https://docs.openvehicles.com/en/latest/components/vehicle_dbc/docs/dbc-primer.html>

We provide example `.dbc` files for Cyder products at:
<https://github.com/cyborg-dynamics-engineering/cyder-vis/tree/main/examples>

To load a `.dbc` file:
1. Open **DBC** and click **Load DBC file…**.
2. Select your `.dbc` file.
3. When connected, choose **Validate files**, review the proposed change and select **Apply validated snapshot**. The receive table shows known messages as named signals with units.

### Using several databases

In **DBC → Manage databases…**, add files, choose a logical bus for each and select which bus the live interface represents. The assignments use bus numbers 1 and 2. **Validate files** stages up to 64 databases. Standard and extended IDs are independent. For each duplicate on a bus, review both file names, messages and signal layouts. Choose a specific source or **Raw only**. Resolve duplicates within one file in the editor. **Cancel changes** discards the draft. A failed validation leaves the current view and filters intact.

After editing an external file, choose **Stage reload** and review all conflicts again. Applying a change waits for Stop All TX, invalidates DBC transmit rows, resets decoded plots and refreshes timing rules. Finish and disarm incident capture first. Continuous recording and the receiver stay active. Use **Record all** for uninterrupted raw coverage. A capture summary records the old and new map fingerprints and the counts already delivered and written at the switch. Numbered MF4 groups such as `[map 1]` begin at the corresponding boundary. The original groups use map 0.

Save a project and keep a portable copy of the DBCs for each revision. Projects include bus assignments, resolutions and normalized file fingerprints. A mismatch opens a draft for relinking and review with sending disabled. To examine a raw group offline, restore the matching project and choose **Use current map in file viewer**. Check the fingerprint against the summary. The viewer uses that snapshot until you change it. Use the decoded capture to see all revisions together.

![CyderVis Decoded Frames](images/cydervis_decoded_frames.png)

### Multiplexed messages

CyderVis reads a single unsigned integer selector (`M`) and chooses the matching branch (`m0`, `m1`, etc.) using its raw bits before scaling. For example, with `tests/multiplex.dbc`, an eight-byte frame on ID `0x123` starting with `00 2A` gives **Mode 0** and **A = 42**. A frame starting with `01 63` gives **Mode 1** and **B = 99**. Both include **Common**. An inactive signal contributes no plot point, CSV measurement or MF4 sample.

The receive table also shows the payload. An unknown mode keeps the selector and common signals with a warning. Short multiplexed frames, multiple or nested selectors and extended mappings (`SG_MUL_VAL_`) show a warning and raw data. Select **Non-decoded frames** to keep these raw frames when filtering. Multiplexed DBC transmission is disabled.

Decoded MF4 uses a separate channel group for each branch. In **Raw + decoded**, open the raw file with the same DBC to see the branches in arrival order. **Decoded signals** alone keeps multiplexed payloads in an additional CAN group or raw CSV rows. Clear the viewer DBC to inspect the bytes without decoding.

---

## Inspecting a Cyder IMU

Open `examples/imu.cydervis` beside the original `examples/imu.dbc`. The **IMU** tab is specific to that profile and device 02. Opening stays offline. The example baseline is synthetic. Check the target and connect the intended local interface on an isolated bench. Use a single requester. The panel collects identity, version fields, periodic status and configuration before display filtering. These are the last values seen, including any late traffic. Compare **Expected** and **Last observed**. Choose **Use observed values as baseline** and save a separate project to retain the comparison.

For each read, stop cyclic transmission, inspect the interface name, select **Arm one read** and click one request. The profile sends only an extended zero-byte GetProductInfo (`000FFF02`) or GetConfig (`00040802`). It has no configuration, flash, calibration, reset or reboot action. A changed database disables the profile. Other devices and unverified mappings require separate evidence.

The Cyder IMU CAN messages specification describes GetProductInfo and ProductInfo, GetConfig and the configuration response set, Ack and Nack. The provided DBC defines the payload layouts. A product read requires ProductInfo. A configuration read requires all ten replies with message numbers 401–406 and 411–414 in hexadecimal and device suffix 02. Status is unsolicited. A matching Ack identifies the command but cannot complete a read alone. A Nack carries a status byte without a request identifier, so attribution requires one requester. CyderVis uses a one-second local deadline after transport acceptance. Missing replies, wrong acknowledgements, malformed responses and device rejections are reported separately. Stop All TX or disconnect cancels a pending read. After an uncertain result, check for late traffic and reconnect before retrying.

Open `examples/imu-simulator.log` in the file viewer with the example DBC for a simulated exchange. GyroFilter.odr_div is 5 against an expected 4. Verify physical response ordering, firmware field offsets and timing against a known device before relying on the results. Firmware builds may publish a different configuration set.

## Monitoring message timing

Open **Timing** beside **Receive**. The count on the button includes timed-out and never-seen IDs even when the DBC selection hides them. Monitoring keeps running while the view is paused. Data frames on the connected interface are tracked separately by numeric ID and standard or extended format. Remote requests and error events cannot satisfy a heartbeat.

Click an ID or enter a hexadecimal ID and set **EXT** for extended frames. Enter the expected period, timeout and startup grace in milliseconds, then click **Set**. For example, try a 10 ms period, 30 ms timeout and 100 ms grace. The supplied IMU DBC needs explicit expectations such as extended ID `80002` for GyroData. Use the actual device configuration to choose periods.

- **Use DBC** restores the message's positive `GenMsgCycleTime` period. The default timeout and grace are three periods. Without a cycle attribute the message is event-driven. **Event-driven** disables deadline checks explicitly.
- **Waiting** applies until the first arrival or the end of the grace period. **Never seen** means the grace expired. After an arrival the status changes to **Late** after one period and **Missing** at the timeout. The receive table replaces stale rates with the status. Open **Events** to review the latest 256 timeout and recovery transitions in application time.
- **Coverage gap** indicates lost receiver coverage, including known queue drops and bus-off. A fresh sample restores coverage for its ID. **Disconnected** stops deadline checks. Reconnecting starts new statistics and a fresh grace period. Overrides stay with the interface name for the current application session.

**Age** measures monotonic time since the last fresh arrival, or elapsed waiting time before the first sample. Period statistics use frame timestamps. Reordered frames count as arrivals but cannot rewind the last sample or clear an outage. **Jitter** is the population standard deviation of measured periods. **Worst gap** includes an ongoing silence.

## Dashboard

Open **Dashboard** and choose **+ Add widget**. Select a display and search the loaded DBC by message, signal or CAN ID. Choose a signal to place the widget. You can also click a signal name in **Receive** to toggle a standalone chart. For a worked example, open `examples/imu-dashboard.cydervis` alongside `examples/imu.dbc`. It opens offline.

- **Chart** shows history. **Value** shows the latest number. **Gauge** and **Bar** show a value within a range. **Indicator** lights up at or above a threshold.
- Choose **+ Text** for a heading or note. Use **Edit** or right-click a widget to change labels, colors, signal and display settings. Changes appear as you edit. You can also duplicate or remove the widget.
- Drag a widget by its header and resize with the bottom right corner. Drag the sheet background or use the scrollbars to move around. **Home** returns to the top left. Set **Grid** to change the spacing between dots. **Snap** aligns moves and resizes to that grid.
- Choose **Save project as…** in the main menu to keep your dashboard and tab groups. Older projects open each saved plot as a chart.

### Combine and stack signals

All rows in a chart share its time axis. Choose **Edit** on a chart, then **+ Overlay** to add a signal on the same Y axis, or **+ Stacked row** to start a separate Y axis below. For example, overlay pitch and roll on the top row and stack gyro data beneath them. Use **Move** to regroup signals and clear **Auto Y** to set limits for one row.

Each chart has its own **Pause**, zoom and **Fit** controls. Drag inside a graph to pan, then choose **Latest** to return to the end of its history. Choose **Edit** to enter a precise time span. **Pause view** freezes all live displays. Acquisition and recording continue.

### Inspect history

**Timeline** brings the dashboard signals together for cursor measurements. The live plots retain 30 seconds of high and low samples from each 10 ms interval. Intermediate samples may be missing.

Hover to inspect a sample. Click twice to set **A** and **B**. Each cursor snaps to a retained sample and shows its value, unit and time. Read the signed time difference and, for matching units, the value difference. Choose **A** or **B** to replace a specific cursor. Drag a lane to pan or use **Pan**, **Zoom** and **Fit**. Red lines mark gaps, including intervals over three times the typical spacing. Spacing is a display heuristic for irregular signals.

Select a trace row and switch to **Dashboard → Timeline** to position the time cursor. Live lanes use app time. Click a sample on the sheet or timeline, then **Show frame** to return to its trace event. Filtered or expired history may leave a sample without an available source.

---

## Transmitting frames

1. Open the **Transmit** tab.
2. Press **+ Add new** to create a new message.
3. Fill out the Cycle (ms), CAN ID (hex) and Data (hex) fields.
4. For extended IDs, select the EXT checkbox.
5. Connect to an interface, then click **Send** to begin transmitting.

> 💡 **Notes:**
> 1. A **Cycle** of `0` designates a *one-shot* message — it sends once each time you click the **Send** checkbox.
> 2. Messages cannot be edited while sending. Uncheck **Send** to stop a cyclic row.
> 3. Disconnecting, stopping the interface or losing the connection disarms every row. The settings remain editable. Even if the next adapter uses the same interface name, check the target and click **Send** on each row you want to rearm.

The tab bar shows how many cyclic rows are active. Click **Stop All TX** from any tab to disarm all rows and discard queued sends, including pending one-shots. During **Stopping TX…** CyderVis blocks new sends while a write already in progress finishes. When the count returns to **0 cyclic**, you can deliberately send again. Receive, plots and recording continue throughout.

This application TX lock only affects CyderVis. It cannot recall a frame already handed to the adapter, stop another client or put the CAN controller into [listen-only mode](https://canlogger.csselectronics.com/canmod-intro/install/secondary-can-troubleshooting/). The controller may still acknowledge bus traffic. Configure silent mode on the controller if your setup requires passive monitoring.

Use **Enter** and **Shift+Enter** to move down and up through editable fields in the same column. **Float32 calculator** converts a number into little-endian or big-endian bytes and copies the result as hex.

## Troubleshooting

- **CyderVis doesn’t connect:**
  Ensure the interface is up in the running-interface list. Check the adapter selection and its canserver log if startup fails.

## Transmit messages from the DBC

Load the same DBC used for decoding on the DBC tab, then select **Add DBC
message** on the Transmit tab. Choose a message to populate its ID, frame format
and named signal fields. Messages start with sending disabled. Enter physical
values for floats and scaled signals; unscaled unsigned fields accept decimal
integers or `0x`-prefixed hex. Bounds, bit widths and scaling are checked before
transmission. **+ Add new** remains available for raw hex frames.

DBC float32/float64 signals must declare `SIG_VALTYPE_` (1 for float32, 2 for
float64). Extended IDs in DBC files include bit 31: ID `0x10302` is written as
`2147549954`. For example:

```text
BO_ 2147549954 SetComplementaryFilter: 8 PC
 SG_ alpha : 0|32@1+ (1,0) [0.001|0.1] "" Device
 SG_ odr : 32|8@1+ (1,0) [0|11] "" Device
 SG_ output_type : 40|8@1+ (1,0) [0|1] "" Device
SIG_VALTYPE_ 2147549954 alpha : 1.
```

Replacing or clearing the DBC disables existing DBC transmit rows. Add them again
to use the new definitions. Multiplexed, overlapping or longer-than-eight-byte definitions
show a reason they cannot be selected. DBC rows always send classic CAN.
Use the FD one-shot panel for FD frames, including short FD payloads.
Ranges with equal minimum and maximum are treated as unspecified.

## CAN FD

The Interface tab reports the current mode and bitrates. Configure the controller before connecting. CyderVis reads back the link settings. The Add interface dialog starts classic links. For an FD link use the [Linux SocketCAN configuration guide](https://docs.kernel.org/networking/can.html) and your adapter instructions. Verify the nominal and data rates with `ip -details link show can0`.

| Backend | Receive | Transmit |
| --- | --- | --- |
| Linux SocketCAN, FD MTU 72, FD enabled and both bitrates reported | Classic and FD together, including headless capture | Classic plus explicitly armed FD one-shot on a writable link |
| Linux FD socket with missing timing information, including typical vcan | Classic and FD together | FD disabled until the controller reports valid rates and mode |
| Linux SocketCAN, classic MTU 16 | Classic | Classic |
| Windows service protocol v1, including FD-capable hardware behind it | Classic | Classic |
| MF4, candump and simulated recorder input on Windows or Linux | Classic and FD | Read only |

The pinned [cross-can frame and interface](https://github.com/cyborg-dynamics-engineering/cross-can/blob/71f14a3d4bc3601c16332de62fa72aa6688d6b8a/src/can.rs) model classic CAN. Linux uses SocketCAN directly. Broker support needs a versioned frame carrying all 64 bytes, FD flags, length, capabilities and both bitrates, and matching driver support. A failed FD socket setup reports an error. A controller in listen-only mode or bus-off cannot send FD.

**Inspect and record.** The receive table and trace show FD, data length code (DLC), byte count, bitrate switching (BRS) and observed error state indicator (ESI). DLC 0–8 maps directly to bytes. Codes 9–15 mean 12, 16, 20, 24, 32, 48 and 64 bytes respectively. Add `@fd`, `@classic`, `@brs` or `@esi` to a trace or raw viewer filter, for example `can0,@fd,@brs,123:7FF`. Flag conditions apply together. The Timing count tooltip splits classic and FD. Timing deadlines, live rows and DBC assignments use the bus, ID and standard or extended format. Classic and FD with that same key share a row. Use Trace for individual frames.

Load `tests/fd.dbc` to inspect a 64-byte standard 0x123 frame and a 12-byte extended 0x123 frame. Click **End** to plot the last two bytes. Use **Raw MF4** or **Raw + decoded** to retain the wire data. Raw MF4 preserves BRS, ESI, DLC, payload length, bytes, direction, interface and reported rates. Structured CSV includes both bitrates when known. Clear the viewer DBC to inspect an unsupported layout.

**Transmit one frame.** Check the adapter and, in two-bus mode, select the TX target. Open **Transmit → CAN FD**, confirm the displayed nominal and data rates, enter a hex ID, select the ID format and BRS, and enter complete hex byte pairs. Use a legal wire length. CyderVis never pads the payload. ESI is observed on receive. Select **Arm once**, then **Send FD**. Editing, Stop All TX, switching buses, disconnect or sending clears the arm. The writer rechecks the link and both rates. A software acceptance event does not confirm delivery.

### Isolated FD bench check

1. Use only two FD-capable adapters on an isolated, properly terminated bench bus. Follow the adapter wiring instructions. Disconnect any vehicle or production network. Configure both links for the same nominal and data rates, for example 500 kbit/s and 2 Mbit/s when supported. Verify both report FD and are up.
2. Connect CyderVis to adapter A. Use a separate CAN tool on B as an independent observer and sender. Send a classic frame and a two-byte FD frame with the same ID from B. Then exercise both ID formats, DLC 9 and 15, with and without BRS. Check the trace, plotted tail fields and raw MF4 readback against B's log.
3. Arm and send one known FD frame from A. Confirm exactly one matching observation on B. Check that a nine-byte draft cannot be sent. Test Stop All TX while armed, unplug and reconnect A and confirm silence until explicitly armed again. Check health and drop counters under the intended load.

The automated suite uses mock interfaces, Linux datagrams and independent MF4 readers. Physical adapter pairs, arbitration, actual bit timing, ESI under fault conditions and sustained throughput still require this bench check.

## Interface controls

The Interface tab lists running interfaces with their bitrate, estimated bus
loading, **Connect / Disconnect** and **Stop** controls. Disconnecting leaves the
interface running. Stopping the connected interface disconnects it first. Other
interfaces continue running. Bus loading is observed independently of the active
connection, estimates frame lengths and bit stuffing, and
shows **—** while the first measurement is pending or the bitrate is unknown.
With FD and BRS, the estimate weights the data phase by the reported rate ratio.
If the data rate is unknown it uses the nominal rate throughout.

Choose **Add interface…** to open the setup window. Its **Start** button
is disabled when the selected interface is already up. Hover it to see why. On
Linux, select a SocketCAN device or **Create virtual CAN** for the next available
`vcanN` name. Interface changes use `ip` via `pkexec`. Install iproute2 and polkit
with a desktop authentication agent.

On Windows, use current win-can-utils with protocol v1, `--list-adapters`, `--device`
and `--name` support. Select **gsusb**, **slcan** or **pcan**, choose a device from
the dropdown, then click **Start**. SLCAN lists the available COM ports.
gsusb lists connected USB adapter interfaces, including unavailable adapters.
PCAN lists attached USB, PCI and LAN channels through PCAN-Basic. Install the PEAK
driver and matching-architecture `PCANBasic.dll`. Use **Refresh** after plugging in
or removing an adapter. Multiple devices require an explicit choice. Busy devices
can be inspected but cannot be brought up until their owning server is stopped.

For gsusb and PCAN, enter an **Adapter nickname** and click **Save name**. Clear
and save to remove it. Names and selections are stored in
`adapter_preferences.json` in `%APPDATA%\CyderVis` on Windows or
`$XDG_DATA_HOME/cydervis` on Linux (default `~/.local/share/cydervis`).
When no JSON file exists, CyderVis reads the previous version's
`adapter_preferences.cfg`. Saving a change writes the new file and leaves the
old one intact.
gsusb names follow the serial number and USB interface, even if the USB address
changes. PCAN names follow the hardware GUID and controller where supported, or
a unique configured PCAN device ID and controller. On older PCAN hardware without
a GUID, assign a unique device ID using PEAK tools first. Missing, default or
duplicate identities cannot be nicknamed safely; the UI explains how to resolve
this. A missing saved adapter is never silently replaced by a different device.
The running-interface list uses the same label as the adapter dropdown, including
its nickname and device details. New service names use the nickname where present,
otherwise the device name (or COM port for SLCAN). Spaces and other characters are
converted to underscores for crosscan's pipe names. Colliding names get a suffix.

CyderVis checks `CYDERVIS_CANSERVER` for an explicit executable path, then an
adjacent `win-can-utils/target/debug/canserver.exe` when running from a source
checkout, then PATH. For example, in PowerShell:

```powershell
$env:CYDERVIS_CANSERVER = 'D:\git\win-can-utils\target\debug\canserver.exe'
just run
```

CyderVis can start several servers and stops only the selected server from its
row. Servers it starts are also stopped when CyderVis exits. For externally
started servers, **Stop** brings the CAN interface down through the service API
and leaves the external process running. Its row disappears when the interface
is down. Use Add interface to start it again. Down, faulted and disconnected
interfaces are excluded from the running-interface list. Server diagnostics
are saved to `canserver_NAME.log` in the application's user-data directory. Use
**Connect** on a running row to connect through crosscan's versioned service
client. Linux continues to use SocketCAN directly.

The Add interface dropdown greys out adapters already running in another
CyderVis instance or started manually with win-can-utils. Matching uses device
selectors and hardware availability, independent of the service name or saved
preferences. Opening the window refreshes discovery. External service starts
and stops also refresh it while open. Busy adapters show their reason in a
tooltip and become available again after the other interface releases them.

## Bus health and capture integrity

**Receive** shows the controller state. An open service can still report **bus-off**. Hover over the bus status or open **Trace** for the controller's RX and TX error counters, received error frames and the active receiver's drop counters. **Unknown** means the driver or service has not supplied a reading. Health updates continue when the display is paused.

| Source | What CyderVis can observe |
| --- | --- |
| Windows CAN service | The active subscription requests all supported error classes. Status reports the bus state and available hardware counters. Service drops count only this client. Local drops count the Rust client's receive queue. The pinned v1 protocol carries an error mask only. Receiving the controller's diagnostic bytes would require a protocol and backend change. |
| Linux SocketCAN | The active receiver requests [error frames](https://docs.kernel.org/networking/can.html) and retains the mask and any supplied bytes. Netlink provides available state and error counters. Local drops come from [SO_RXQ_OVFL](https://man7.org/linux/man-pages/man7/socket.7.html) on this socket. There is no service queue. |

Use `0~0,#40` to isolate delivered bus-off errors in Trace. With **Follow filters** the same mask applies to the recorder. Keep **Non-Decoded Frames** selected in the DBC filter. **Record all** keeps delivered error events regardless of the display selection.

**Incomplete recording** indicates observed receiver loss, a failed write or an unexpected end. The warning stays visible after recording stops. Read the companion `.capture.jsonl` file for the event, reason and separate counts. A normal finish after observed loss still has `incomplete` set. If the final entry is missing, treat the capture as unfinished. A full disk may also prevent writing the summary.

Counters restart on reconnect. Each recording uses its own starting counts. Intentional filtering, evicted trace rows, plot reduction and other clients' losses do not count as receiver loss. Status is sampled about once per second. Socket overflow is reported with a later received packet. A drop after the last reading or a frame lost upstream may be undetectable.

## Recording CSV or MF4

On the Trace tab, choose a recording folder, **Raw frames**, **Decoded signals**
or **Raw + decoded**, and the **CSV / MF4 radio toggle** (MF4 is selected by default). Connect to the CAN bus,
then select **Start recording**. Stopping a recording, disconnecting or closing
the application finalizes the files. Wait for finalization before opening
an MF4 file. Both modes create separate raw and decoded files with unique names.
The controls show their paths; existing recordings are never overwritten.

Choose the scope before starting. The top bar shows the active scope next to **Stop recording**.

- **Record all** is the default. A raw file includes every frame delivered by the receiver, including unknown IDs and any remote or error events the backend supplies. Neither the DBC selection nor the trace expression limits this capture.
- **Follow filters** saves subsequent frames only when they pass both the live DBC selection and the applied trace expression. An empty expression excludes error frames. Apply a mask such as `0:0,#FFFFFFFF` to include delivered errors.

Use **Pause view** beside **Receive** to freeze the table, plots and trace. The recorder and bus monitor keep running. **Resume view** returns to the latest data. The bounded display history can discard older samples while the view is paused.

Keep the companion `.capture.jsonl` file with the data files. It lists their names, interface, scope and final counts. For **Follow filters**, each selection entry includes the applied trace text, DBC selection, treatment of non-decoded frames, microseconds since capture began and the number of frames already delivered. The selection applies from the next frame. A null message list means all defined messages. An empty list selects none.

Decoded capture requires the loaded DBC. Unknown, remote and error frames, and frames with
truncated or non-finite signals, do not produce decoded MF4 samples; decoded
CSV keeps them as raw-frame rows. Values are saved
before display rounding, with their units.

Receive timestamps prefer the adapter's hardware clock when the Windows CAN
service supplies one. The hardware counter is aligned once to the application's
timeline, preserving hardware-measured intervals despite USB, service or UI
delays. Frames without a hardware timestamp use the service's host timestamp.
On Linux, CyderVis requests [kernel receive timestamps](https://docs.kernel.org/networking/timestamping.html) with `SO_TIMESTAMPNS` and retains microseconds. A missing timestamp uses app time and is labelled **fallback**. Reconnecting starts a new alignment.

### Identifying events and clocks

The trace and **Copy raw** include the interface, event and clock. **Submitted** marks a software write request at dispatch. **Accepted** marks a successful return from the service or socket. **Failed** records a rejected write. None proves that a peer received the frame. **Local echo** identifies traffic attributed to this computer. CyderVis leaves reception of its own echoes disabled. **RX** identifies an independently received frame, even when its ID and bytes are identical to a command. Only incoming traffic updates heartbeat timers and receive values. See the [broker event definitions](https://github.com/cyborg-dynamics-engineering/cross-can/blob/71f14a3d4bc3601c16332de62fa72aa6688d6b8a/docs/client-protocol-v1.md#L222-L239) and [SocketCAN receive flags](https://docs.kernel.org/networking/can.html).

**Hardware** means a confirmed adapter clock. **Device** identifies a supplied counter of unconfirmed origin. **Host** is the Windows service clock, **kernel** is a Linux socket timestamp and **app** uses the application's monotonic clock. Watch for **start**, **fallback**, **wrap**, **restart** and **backstep**. A backward jump over one second on a device counter restarts alignment, except near a 32-bit wrap. Smaller backward steps retain the original spacing. Treat latency across a restart or fallback with caution.

New raw MF4 files assign **BusChannel** from 1 in order of first use. The interface name is stored in the acquisition source. **Dir** is 0 for RX and 1 for TX. CyderVis reserves 2 for unknown. The additional byte channels use 0 for unknown and the following codes.

| Channel | Codes |
| --- | --- |
| CyderEvent | 1 RX, 2 local echo, 3 submitted, 4 accepted, 5 failed, 6 TX with no further detail |
| CyderClock | 1 hardware, 2 host, 3 kernel, 4 app, 5 device |
| CyderChange | 1 stable, 2 fallback, 3 restart, 4 wrap, 5 backstep, 6 start |
| CyderRTR | 1 remote request, 0 otherwise |

The separate `Cyder_TxAttempt` group keeps submissions and failures out of the CAN bus event count. With compact CSV or decoded-only MF4, retain the matching `.events.csv` file for per-event timing, direction and raw bytes. Compact recordings omit software attempts. Select a row in the MF4 viewer to see its source, or enable **Structured CSV** before converting to include these fields. Older recordings keep their original channel numbers and show unknown for missing metadata.

### Choosing a time origin

The hardware timestamp indicator appears only for adapters with confirmed
hardware capability: gsusb firmware advertising its hardware timestamp feature
(including the SH-C31A with supported firmware) and PCAN devices reporting that
capability. It shows **Hardware timestamping enabled** after receiving hardware
ticks. Waiting, disabled and host-fallback states explain why hardware timing
is not currently confirmed. Unknown, unsupported, SLCAN and virtual interfaces
do not show the indicator.

The **Time origin** radio buttons apply to both the trace and new recordings:

- **System epoch**: seconds since 1970-01-01 UTC, aligned to the system clock at
  app launch. Later wall-clock changes do not change hardware intervals.
- **App time** (default): seconds since the application started.
- **Restart on recording**: reset to zero after each successful recording start.
  Before the first recording, use app time. Older or queued frames may have
  negative times after the origin resets.

Time-origin controls are locked while recording. Changing the origin changes
the displayed time and saved offsets while retaining the hardware intervals.

Direct CSV recordings use **Time**, **Name**, and **Value**, matching the MF4
viewer and its CSV export. Time is in seconds for the selected origin. Raw rows
are named **Raw Frame**, with values such as `100#0000000000000000` and no time
or adapter prefix. Decoded CSV has one row per `Message.Signal`, with its value
and unit. Frames that cannot be decoded remain **Raw Frame** rows in decoded
CSV recordings. MF4 raw files use the standard CAN
bus logging layout; decoded files contain time series named `Message.Signal`.
MF4 time channels use seconds for the selected origin. Raw and decoded files
share the same UTC origin in their headers: 1970 for system epoch, app launch for
app time, or recording start when restarting on recording. Adding that header
time to a channel's offset gives the same absolute UTC time in every mode.

MF4 capture uses a Rust writer compiled into CyderVis; no Python installation or
additional recording software is required. It writes uncompressed MDF 4.10 files
in bounded chunks directly to the recording folder, with periodic flushes during
capture. Stop recording or close CyderVis normally to save the final chunk.

## Triggered recording

On **Trace**, select a recording folder and time origin. Connect, open **Triggered recording** and set the intervals, maximum history in frames, number of clips to keep and whether to rearm automatically. **Arm triggered recording** begins buffering all raw events on this connection, including frames hidden by either filter. This works independently of the continuous recorder and view pause. The time origin stays fixed for this run. **Restart on recording** uses the instant of arming.

- **Manual marker** starts a clip immediately.
- **Missing heartbeat** uses the hex ID, format and rule set in Timing. A timeout marks its actual deadline. Recovery during the clip adds a note. Disarm to edit that rule.
- **Rising threshold** uses a DBC signal's physical value. The first value at or above the limit triggers. To trigger again, the value must first fall to or below the limit minus the positive hysteresis. Inactive multiplex branches are ignored.
- **Bus state change** marks a transition between two reported states. Polling can miss short transitions.

The first trigger fixes the window. For 10,000 ms before and 5,000 ms after, an event at 12 s saves arrivals from 2 s inclusive to 17 s exclusive. Further triggers during the window add markers without extending it. Arrival time controls inclusion and deadlines, including on a quiet bus. Raw frame timestamps retain the original device or host timing. **Disarm**, disconnect or close to finish early. The viewer flags shortened clips.

With **Auto rearm** enabled, buffering continues into the next incident. At the clip limit the next trigger deletes the oldest MF4 and companion file created during this run. Move any clips you want to keep to a separate location. Earlier runs and continuous recordings are left alone. A disk error disarms the recorder and shows an error. Check free space before rearming.

Keep each raw MF4 together with its `.trigger.json`. Open the MF4 in the viewer for the reason, times and **Incident details**. Expect reduced history during warm-up or when the frame limit is reached too early. Check for known drops, bus outages, an unfinished write or a shortened window. The log retains up to 256 markers and 256 coverage notes per clip and reports overflow. A missing or unreadable companion file leaves the raw frames without this context.

## Replaying a recording

In the MF4 viewer, load a capture, optionally apply a DBC or filter, then choose **Open timeline**. **Play**, **Pause replay**, **Seek**, **Step back** and **Step forward** operate on file events only. Playback never connects to a CAN interface or transmits frames. **Events** jumps to the first retained event at or after a marker or gap. Select a table row to move the time cursor, or click a plotted sample to locate the corresponding record. Stored signal files work without a raw source or DBC.

Set **A** and **B** on samples, or use **Mark event** to mark exact frame times. **Save A–B MF4…** writes the filtered interval including both endpoints to a new file. Keep the companion `.trigger.json` for in-range markers and coverage notes. The slice retains the file epoch and microsecond offsets. Integer channels retain their signed or unsigned values. The slice can contain classic and FD frames. Timeline indexing is optional and limited to two million events, four million samples and 4,096 lanes. Use filters or paged browsing for larger files.

## Viewing a saved MF4 capture or candump log

Choose **Main menu → MF4 viewer**, then **Open MF4…** or **Open log…**. The log reader accepts compact [can-utils candump](https://github.com/linux-can/can-utils/blob/master/candump.c) output such as `(1710000000.123456) can0 123#FF`. Use three digits for standard IDs and eight for extended IDs. Remote requests support `#R` and `#R8`. FD uses `##`, one flag digit and a legal wire payload length. Optional R or T suffixes indicate direction. An absent direction stays unknown. The reader reports the line of invalid data, including truncated hex. ASC is unsupported. Logs are indexed on disk up to 16 million events and 2048 bytes per line.


Choose a channel group to browse raw CAN frames or recorded signal values with
their units. **Previous**, **Next**, and the page number let you navigate the
entire group. Select a row and use **Copy row** to copy its values. MF4 times are relative to the file's start time, shown above the table in UTC. Logs display original timestamps. Their timeline starts at the first event.

The table has **Time**, **Name**, and **Value** columns. Every decoded signal is
a separate row named `Message.Signal`, with units included in its value where
available. Undecoded messages are named **Raw Frame** and show only the candump
frame string, for example `100#0000000000000000`, without an adapter or timestamp
prefix. Time remains in its own column. CAN FD uses `ID##flagsDATA`, and remote
frames use `ID#Rlength`.

For raw CAN files, **Load DBC…** decodes messages into individual signal rows.
**Clear DBC** returns those messages to raw-frame rows. Decoded MF4 signal files already
contain their values and do not need a DBC. The viewer can remain open while
using a live CAN interface; it reads files without transmitting their frames.
CAN FD decoding covers signals through bit 511. Incomplete or unsupported layouts remain available as raw frames.

The built-in Rust reader opens CyderVis recordings and row-based MDF 4 captures
with uncompressed, deflate, or transposed-deflate data, including files made by
the earlier Python recorder. Reads run in the background and only the requested
page is displayed. Unsupported layouts or conversions are reported explicitly.
The viewer supports up to 256 leaf channels per group, 65,536-byte records,
128 MiB decompressed blocks and 16 million indexed records in unsorted files.
Sorted recordings use direct access without a per-record index.

Without a DBC, use **Apply filter** with candump syntax to select CAN frames.
With a DBC loaded, **Filter messages…** lists decoded message types present in
the capture. Use the checkboxes, **Select all**, **Deselect all**, and
**Non-Decoded Frames** to choose what to display. Stored signal groups are
retained. Filters affect both browsing and CSV export.

**Structured CSV** sorts by time, then by source group and record, retaining signal order within a frame. It indexes up to 16 million selected events. The source coordinates let you join rows for one frame. Time is in seconds with up to nine decimal places. For MF4 add StartTimeNs as the epoch. For logs Time already contains the original seconds. Interface, bus, direction, event, clock and clock changes accompany the hexadecimal ID, standard or extended format, RTR, error, FD, BRS, ESI, raw DLC, byte length and hexadecimal data. Signal, numeric Value, Unit and Note have separate columns. Keep wide unscaled integers as decimal integers when importing. Plots use floating point.

To restrict either CSV format, set both timeline marks and check **CSV between A and B**. The microsecond interval includes both endpoints and respects the current filters.

**Convert to CSV…** calculates the output size, opens the native save dialog,
then shows the estimated size and row count before conversion begins. Export
includes all channel groups with the current filters and DBC decoding, using
the same Time, Name, Value layout as the table by default. Row counts refer to individual
signals, so a decoded frame may produce several CSV rows. Close the viewer to cancel an operation. A partial conversion does
not replace an existing CSV.

## Recording on Linux without a display

Save a project on the desktop with the recording scope, output format, DBC references, timing rules and optional triggers. Copy the project and matching databases to the device. Configure and bring up the intended SocketCAN interface locally. Use a dedicated output directory. Run the following as the recording user.

```sh
cydervis record --interface can0 --project bench.cydervis --triggers --check
cydervis record --interface can0 --project bench.cydervis --output ./field --triggers --rotate-seconds 60 --rotate-frames 100000 --quota-bytes 4000000000
```

**Check** validates the selected project and trigger rules without opening a device or creating output. The command requires an explicit local interface. It starts no desktop, network listener, IMU requests or transmit scheduler. It skips saved TX templates. The terminal reports the interface, recording scope, rotation, drops, disconnects and errors. Capture summaries record loss and completion. Redirect standard error to the service journal for long deployments.

Continuous recording uses the saved filters when **Follow filters** is selected. Add `--triggers` to keep raw incident windows as well. Rotation starts a new segment after the first of the frame or time limits. These examples show the defaults. Each segment is counted in received frames before filtering. The byte quota covers both recording directories. CyderVis checks it at rotation, when a trigger opens or closes, and periodically during writes. Buffered data and the final MF4 index can briefly exceed the quota. Leave disk headroom for the largest active segment and incident.

- **cydervis-continuous** holds unique segment folders. Only completed recorder-owned segments are eligible for oldest-first deletion. Move a segment elsewhere to preserve it.
- **cydervis-protected** keeps every incident and its trigger JSON. Headless mode overrides desktop incident-count rotation. When protected or unfinished data fills the quota, recording exits with a storage error. Archive those files before restarting.

Use Ctrl+C, SIGTERM or `--duration-seconds 600` for a normal stop. Wait for finalization. A nonzero exit indicates an error. After an interruption, restart with the same command. The recorder reports and preserves unfinished `.writing` segments and incomplete incidents. Keep them separately for investigation. Use `.complete` segments with a final capture summary for analysis and check the recorded loss flags.

For a local rehearsal, append `--simulate input.log` to feed an ordered candump log through a virtual interface matching `--interface`. No bus is opened. Add `--realtime` to pace the feed at the original timestamps. Simulation works on Windows and Linux.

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

## Investigating a raw field

Select a data frame in **Trace**, or open the file viewer timeline and step to an event. Choose **Inspect bits…** to open a separate preview. No DBC is required. The grid shows the selected payload with DBC bit indices. Choose Intel or Motorola, then click both endpoints. For a 12-bit Intel example click bit 4 and bit 15. For a Motorola field beginning at bit 7, click bit 7 and bit 12. The sequence crosses from bit 0 to bit 15. You can also enter the start and width directly.

Set **Signed**, factor, offset and unit. The preview and lane use the selected layout for the same bus, ID and format. A live preview follows up to 8,192 matching trace samples until the connection changes. A file preview reads up to 100,000 matching events in the filtered selection. A short payload creates a gap. Choose **Learn noise** to dim bits that differ from the selected frame in any retained sample. **Clear mask** restores their appearance. Both actions leave the payload, plot and recording untouched.

Open a destination in the DBC editor, or start a new database there. Give the proposal a signal name and choose **Add to DBC editor…**. Overlaps or invalid layouts leave the editor unchanged. Review the unsaved signal and use **Save as…** to choose a file. Close and discard to cancel. Reopen the original capture with the saved DBC to check the values.

## Creating and editing DBC files

The **DBC** tab contains **Load DBC file…** for live CAN decoding, a display of
the loaded path, and **Clear DBC**. Connected changes require validation and review. **Filter…** selects decoded message types from the loaded database,
with **Select all**, **Deselect all**, and **Non-Decoded Frames** controls matching
the MF4 viewer. This selection applies to live received data and trace. It also
limits future recordings when **Follow filters** is selected.
The DBC selection can be changed while connected and is retained on reconnecting
to the same DBC. A reload keeps selected names that remain available. Clearing all definitions resets the selection.

Open **DBC → Open DBC tool…** to create a database or open an existing
`.dbc` file. The tool works without connecting to a CAN interface.

In **Decoded editor**, select **Database / Nodes** to edit the version and node
list. **+ Message** creates a CAN message. Select it to edit its name, decimal
or hexadecimal CAN ID, standard/extended format, payload length and transmitter.
Use **+ Signal** to add a signal, then edit its bit layout, byte order, signed
or floating-point type, factor, offset, range, units, receivers and multiplexing.
Physical values use `raw × factor + offset`. Comments and value labels are also
editable. Change the raw integer and meaning directly in the value-label cells.
**Apply changes** validates the form and updates the DBC definition. **Revert form** restores the last applied values.

Switch to **Raw DBC** to edit the source directly. Switching back parses it into
the readable forms. Invalid source remains in the raw editor until corrected.
Additional attributes, global value tables and other ancillary statements are
preserved during form edits; references follow changed message IDs and signal
names. Deleting a definition removes metadata referencing that definition.

**Validate** checks the database. **Save** and **Save as…** write a `.dbc` file
using the native file picker when a destination is needed. UTF-8 and Windows-1252
files can be opened; saves use UTF-8. New, Open and closing the tool prompt before
discarding unsaved edits. To use the edited file for live decoding or MF4 viewing,
save it and load it through the corresponding DBC picker.

## Inspecting the live trace

Select **Trace** to see the frame table. Expand **Recording & filters** to change recording options or filter the table. Select **Receive** for the latest values grouped by ID.

Set **Capacity** on **Trace** to keep between 1 and 100,000 matching frames. The default is 8,192. The count and elapsed time cover the first through last retained timestamps. Only frames passing the DBC selection and applied trace filter take space. Changing either filter removes excluded rows. Widening a filter includes future matches and cannot restore discarded traffic.

**Follow** selects the newest arrival. Click a row or search to inspect a fixed event. **Pause view** freezes the visible history while acquisition and recording continue. **Resume view** returns to the latest traffic. Search by hex ID, consecutive payload bytes such as `0A FF`, or both. **Next** and **Previous** wrap within the retained history.

The table gives each event a number, timestamp in seconds and signed delta in microseconds from the previous displayed event. Yellow bytes differ from the previous retained frame for that bus, ID, standard or extended format and frame type. Select a row for active DBC values. **Copy raw** includes the bus, time, ID, format, length and payload.

**Bookmark** saves a reference to the selected event. Keep up to 64 in the **Bookmarks** menu. An expired reference explains that the row left the history. **Pin frame** holds a separate copy of one frame, which **Copy pin** can still copy after eviction.

## Trace filters

Use **Apply filter** on the Trace tab to select traffic with candump syntax. An
empty field shows all data frames. Comma-separated rules use OR. Add `j` to use
AND. Invalid input leaves the previous filter active. Filtering does not change
the receive table or plots.

Examples: `123:7FF` selects ID 123 (including extended and remote frames).
`123:C00007FF` selects only standard data frames with that ID.
`00000123:DFFFFFFF` selects only extended ID 123; `400~700` excludes IDs matching
that mask. `0~0,#FFFFFFFF` selects error frames only, when supplied by the CAN
backend. An optional interface prefix such as `can0,123:7FF` is accepted.

See the [candump manual](https://manpages.debian.org/testing/can-utils/candump.1.en.html)
for ID, mask, inversion, error-mask and join semantics.
