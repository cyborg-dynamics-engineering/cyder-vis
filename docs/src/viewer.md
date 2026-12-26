# Replay, filter and export

## Viewing a saved MF4 capture or candump log

You can do this with all adapters disconnected. To practise, use [imu-simulator.log](https://raw.githubusercontent.com/cyborg-dynamics-engineering/cyder-vis/main/examples/imu-simulator.log) with [imu.dbc](https://raw.githubusercontent.com/cyborg-dynamics-engineering/cyder-vis/main/examples/imu.dbc). Keep the originals and export to a different file.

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

Without a DBC, use **Apply filter** with the [same ID and candump expressions as Trace](trace.md#trace-filters). For example, `00080302 | 00080102` selects either of two extended IDs. This filter belongs to the open file.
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

## Replaying a recording

In the MF4 viewer, load a capture, optionally apply a DBC or filter, then choose **Open timeline**. **Play**, **Pause replay**, **Seek**, **Step back** and **Step forward** operate on file events only. Playback never connects to a CAN interface or transmits frames. **Events** jumps to the first retained event at or after a marker or gap. Select a table row to move the time cursor, or click a plotted sample to locate the corresponding record. Stored signal files work without a raw source or DBC.

Set **A** and **B** on samples, or use **Mark event** to mark exact frame times. **Save A–B MF4…** writes the filtered interval including both endpoints to a new file. Keep the companion `.trigger.json` for in-range markers and coverage notes. The slice retains the file epoch and microsecond offsets. Integer channels retain their signed or unsigned values. The slice can contain classic and FD frames. Timeline indexing is optional and limited to two million events, four million samples and 4,096 lanes. Use filters or paged browsing for larger files.
