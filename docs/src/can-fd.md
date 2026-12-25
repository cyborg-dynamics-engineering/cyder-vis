# Classic CAN and CAN FD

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
