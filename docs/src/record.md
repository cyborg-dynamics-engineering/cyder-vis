# Record a capture

## Recording CSV or MF4

On **Trace**, expand **Recording & filters**. Choose a recording folder and select **Raw frames**, **Decoded signals** or **Raw + decoded**. Choose **CSV** or keep the default **MF4**. Connect to the CAN bus, then select **Start recording**. Stopping a recording, disconnecting or closing
the application finalizes the files. Wait for finalization before opening
an MF4 file. **Raw + decoded** creates separate raw and decoded files with unique names.
The controls show each path. CyderVis keeps existing recordings intact.

Choose the scope before starting. The top bar shows the active scope next to **Stop recording**. [See the recording controls](tabs.md#recording-and-filters).

- **Record all** is the default. A raw file includes every frame delivered by the receiver, including unknown IDs and any remote or error events the backend supplies. Neither the DBC selection nor the trace expression limits this capture.
- **Follow filters** saves subsequent frames only when they pass both the live DBC selection and the applied trace expression. An empty expression excludes error frames. Apply a mask such as `0:0,#FFFFFFFF` to include delivered errors.

Under **Follow filters**, ticking a [saved filter](receive.md#save-and-reuse-filters) in Trace changes what the recorder accepts immediately. Check the selection before starting. The Receive filter only hides rows in that table and has no effect on either scope.

**Pause view** freezes the table, plots and trace. The recorder and bus monitor keep running. **Resume view** returns to the latest data. The bounded display history can discard older samples while the view is paused.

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

[Capture a missing heartbeat on Linux](guided-examples.md#capture-a-missing-heartbeat) to practise setting a timeout, creating a gap in traffic and checking the resulting MF4.

On **Trace**, select a recording folder and time origin. Connect, open **Triggered recording** and set the intervals, maximum history in frames, number of clips to keep and whether to rearm automatically. **Arm triggered recording** begins buffering all raw events on this connection, including frames hidden by either filter. This works independently of the continuous recorder and view pause. The time origin stays fixed for this run. **Restart on recording** uses the instant of arming.

- **Manual marker** starts a clip immediately.
- **Missing heartbeat** uses the hex ID, format and rule set in Timing. A timeout marks its actual deadline. Recovery during the clip adds a note. Disarm to edit that rule.
- **Rising threshold** uses a DBC signal's physical value. The first value at or above the limit triggers. To trigger again, the value must first fall to or below the limit minus the positive hysteresis. Inactive multiplex branches are ignored.
- **Bus state change** marks a transition between two reported states. Polling can miss short transitions.

The first trigger fixes the window. For 10,000 ms before and 5,000 ms after, an event at 12 s saves arrivals from 2 s inclusive to 17 s exclusive. Further triggers during the window add markers without extending it. Arrival time controls inclusion and deadlines, including on a quiet bus. Raw frame timestamps retain the original device or host timing. **Disarm**, disconnect or close to finish early. The viewer flags shortened clips.

With **Auto rearm** enabled, buffering continues into the next incident. At the clip limit the next trigger deletes the oldest MF4 and companion file created during this run. Move any clips you want to keep to a separate location. Earlier runs and continuous recordings are left alone. A disk error disarms the recorder and shows an error. Check free space before rearming.

Keep each raw MF4 together with its `.trigger.json`. Open the MF4 in the viewer for the reason, times and **Incident details**. Expect reduced history during warm-up or when the frame limit is reached too early. Check for known drops, bus outages, an unfinished write or a shortened window. The log retains up to 256 markers and 256 coverage notes per clip and reports overflow. A missing or unreadable companion file leaves the raw frames without this context.
