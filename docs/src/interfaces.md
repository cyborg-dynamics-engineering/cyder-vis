# Interfaces and two buses

## Connect and receive data in CyderVis

1. Open the **Interface** tab to see running CAN interfaces, their configured bitrate and estimated bus loading.
2. If your device is not running, choose **Add interface…**, select its adapter and bitrate, then click **Start** in the new window.
3. Click **Connect** on its row to begin receiving frames. By default, use **Disconnect** before selecting another interface.

Open [Receive](receive.md) to see the latest payload for each ID, or [Trace](trace.md) to follow individual arrivals. On Linux you can [test both views with a virtual CAN pair](index.md#try-the-dashboard-on-linux).

## Interface controls

The **Interface** tab lists running interfaces with their bitrate, estimated bus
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

On [macOS](getting_started_macos.md), choose **gsusb** or **slcan**. CyderVis discovers running channels automatically. **External** means another app started the server. Disconnect in CyderVis and stop that server where it was started.

Windows Setup and the portable executable include the CAN server. Select **gsusb**, **slcan** or **pcan**, choose a device from
the dropdown, then click **Start**. SLCAN lists the available COM ports.
gsusb lists connected USB adapter interfaces, including unavailable adapters.
PCAN lists attached USB, PCI and LAN channels through PCAN-Basic. Install the PEAK
driver and matching-architecture `PCANBasic.dll`. Use **Refresh** after plugging in
or removing an adapter. Multiple devices require an explicit choice. Busy devices
can be inspected but cannot be brought up until their owning server is stopped.

For gsusb and PCAN, enter an **Adapter nickname** and click **Save name**. Clear
and save to remove it. Names and selections are stored in
`adapter_preferences.json` in `%APPDATA%\CyderVis` on Windows,
`~/Library/Application Support/CyderVis` on macOS or `$XDG_DATA_HOME/cydervis` on Linux (default `~/.local/share/cydervis`).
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

CyderVis can start several servers and stops only the selected server from its
row. Servers it starts are also stopped when CyderVis exits. For externally
started Windows servers, **Stop** brings the CAN interface down through the service API
and leaves the external process running. Its row disappears when the interface
is down. Use Add interface to start it again. Down, faulted and disconnected
interfaces are excluded from the running-interface list. Server diagnostics
are saved to `canserver_NAME.log` in the application's user-data directory. Use
**Connect** on a running row to connect through crosscan's versioned service
client. Linux continues to use SocketCAN directly.

The Add interface dropdown greys out adapters already running in another
CyderVis instance or started manually with canserver. Matching uses device
selectors and hardware availability, independent of the service name or saved
preferences. Opening the window refreshes discovery. External service starts
and stops also refresh it while open. Busy adapters show their reason in a
tooltip and become available again after the other interface releases them.

## Use a workspace preset

When a [loaded workspace](workspace.md#transfer-a-workspace) contains interface presets, **Workspace interfaces** appears beside the running count. Hover over a preset to see its driver and device. Select it to open **Add interface…** with the saved settings. A disabled entry means its driver is unavailable on this platform.

If the requested adapter is missing, plug it in and choose **Refresh**. CyderVis waits for a match. To use a replacement, select it explicitly and verify its bitrate. Check the actual link settings for [CAN FD](can-fd.md). If the device is already running, use **Connect** on its row. Otherwise review the settings, choose **Start**, then **Connect**.

## Following a gateway across two CAN buses

[![Two offline buses with Bus 1 selected, View both maps, Record both, Single bus and the disabled TX target control](images/two-buses.png)](images/two-buses.png)

Choose **Interface → Enable two buses**. Select either bus button and connect a different adapter on each. You can assign both DBCs in a project first, or load each DBC while its slot is selected. Later DBC edits affect only the focused slot. The receive table, history, filters, timing, plots, triggers and recording controls follow that slot. Both receivers keep running. Hover a bus for health counters. To return to **Single bus**, stop any joint recording, disconnect the unwanted adapter and select the slot to keep. The other slot's session is discarded.

The new bus starts with the same saved filter names and no checks. Each bus has its own **Receive** and **Trace** selections. [Export a workspace](workspace.md#choose-what-to-save) before leaving two-bus mode to keep both setups.

**Record both…** creates one raw MF4 with stable channels 1 and 2, including frames hidden by filters. It can run alongside per-interface recordings. Disconnecting a device leaves the other receiver running. Reconnect the same adapter to resume its channel. Keep the adjacent `.trigger.json` for drop and reconnect markers. The first event after reconnect also carries a clock restart flag. Choose **Stop joint recording**, then **View both maps** and open the raw file. This uses the current DBC snapshots by numbered channel. Check the assignments against the capture before decoding. Use structured CSV to retain the interface, channel and ID format on every row.

Each clock's first sample is aligned independently to its arrival on the host. Later samples preserve source intervals. The signed µs values show the difference between aligned timestamps and host arrival, including queue delay and drift. **Cross-bus timing is uncalibrated.** Verify gateway latency with a shared hardware clock.

Entering two-bus mode or switching focus stops all sends. Choose **Select bus … for TX**, check the adapter name, then explicitly start sends on that bus. Stop All TX, loss of the target and reconnection clear the selection. CyderVis never forwards frames between the two interfaces.

## External canserver override

The Mac and Windows packages use their own server by default. For development, set `CYDERVIS_CANSERVER` to the absolute path of a trusted executable before launching CyderVis. To use the packaged server again, remove the variable and restart CyderVis.

On macOS, the override can be scoped to one launch.

```sh
CYDERVIS_CANSERVER="/path/to/canserver" /Applications/CyderVis.app/Contents/MacOS/cydervis
```

On Windows, use PowerShell.

```powershell
$env:CYDERVIS_CANSERVER = 'C:\Tools\canserver.exe'
& "$env:LOCALAPPDATA\Programs\CyderVis\cydervis.exe"
Remove-Item Env:CYDERVIS_CANSERVER
```

On a normal launch, CyderVis checks the override locally. This build supports v0.2.2, v0.2.3 and v0.2.4 and recommends v0.2.4 for older versions. A newer incompatible version triggers a warning listing compatible releases. Use **Main menu → Check for updates…** to look for a newer CyderVis. Opening a project or workspace directly skips the prompt.
