# Timing and bus health

## Monitoring message timing

Open **Timing**. To see the latest payloads at the same time, [split the workspace](workspace.md#arrange-tabs) and keep **Receive** in the other pane. The count on the button includes timed-out and never-seen IDs even when the DBC selection hides them. Monitoring keeps running while the view is paused. Data frames on the connected interface are tracked separately by numeric ID and standard or extended format. Remote requests and error events cannot satisfy a heartbeat.

Click an ID or enter a hexadecimal ID and set **EXT** for extended frames. Enter the expected period, timeout and startup grace in milliseconds, then click **Set**. For a device that sends every 10 ms, try a 10 ms period, 30 ms timeout and 100 ms grace. The supplied IMU DBC needs explicit expectations. For **GyroData**, use extended ID `00080102` and the period configured on the device.

The built-in snapshot has no arriving frames, so its Timing controls are disabled. [Capture a missing heartbeat](guided-examples.md#capture-a-missing-heartbeat) on a virtual Linux bus to see **Missing**, **Timeout** and **Recovery** in action.

- **Use DBC** restores the message's positive `GenMsgCycleTime` period. The default timeout and grace are three periods. Without a cycle attribute the message is event-driven. **Event-driven** disables deadline checks explicitly.
- **Waiting** applies until the first arrival or the end of the grace period. **Never seen** means the grace expired. After an arrival the status changes to **Late** after one period and **Missing** at the timeout. The receive table replaces stale rates with the status. Open **Events** to review the latest 256 timeout and recovery transitions in application time.
- **Coverage gap** indicates lost receiver coverage, including known queue drops and bus-off. A fresh sample restores coverage for its ID. **Disconnected** stops deadline checks. Reconnecting starts new statistics and a fresh grace period. Overrides stay with the interface name for the current application session.

**Age** measures monotonic time since the last fresh arrival, or elapsed waiting time before the first sample. Period statistics use frame timestamps. Reordered frames count as arrivals but cannot rewind the last sample or clear an outage. **Jitter** is the population standard deviation of measured periods. **Worst gap** includes an ongoing silence.

## Bus health and capture integrity

**Receive** shows the controller state. An open service can still report **bus-off**. Hover over the bus status or open **Trace** for the controller's RX and TX error counters, received error frames and the active receiver's drop counters. **Unknown** means the driver or service has not supplied a reading. Health updates continue when the display is paused.

| Source | What CyderVis can observe |
| --- | --- |
| Windows CAN service | The active subscription requests all supported error classes. Status reports the bus state and available hardware counters. Service drops count only this client. Local drops count the Rust client's receive queue. The pinned v1 protocol carries an error mask only. Receiving the controller's diagnostic bytes would require a protocol and backend change. |
| Linux SocketCAN | The active receiver requests [error frames](https://docs.kernel.org/networking/can.html) and retains the mask and any supplied bytes. Netlink provides available state and error counters. Local drops come from [SO_RXQ_OVFL](https://man7.org/linux/man-pages/man7/socket.7.html) on this socket. There is no service queue. |

Use `0~0,#40` to isolate delivered bus-off errors in Trace. With **Follow filters** the same mask applies to the recorder. Keep **Non-Decoded Frames** selected in the DBC filter. **Record all** keeps delivered error events regardless of the display selection.

**Incomplete recording** indicates observed receiver loss, a failed write or an unexpected end. The warning stays visible after recording stops. Read the companion `.capture.jsonl` file for the event, reason and separate counts. A normal finish after observed loss still has `incomplete` set. If the final entry is missing, treat the capture as unfinished. A full disk may also prevent writing the summary.

Counters restart on reconnect. Each recording uses its own starting counts. Intentional filtering, evicted trace rows, plot reduction and other clients' losses do not count as receiver loss. Status is sampled about once per second. Socket overflow is reported with a later received packet. A drop after the last reading or a frame lost upstream may be undetectable.
