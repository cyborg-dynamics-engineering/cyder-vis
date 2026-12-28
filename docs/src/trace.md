# Trace and raw fields

## Inspecting the live trace

To practise offline, choose **Interface → Open snapshot**. The last row is frame 1,803 on the demonstration bus. Its two floating-point values are 10° pitch and 20° roll.

Select **Trace** to see the frame table. Use the filter bar at the top to limit events. Expand **Recording & filters** at the bottom for [recording and triggers](record.md). Select [Receive](receive.md) for the latest values grouped by ID.

Set **Capacity** on **Trace** to keep between 1 and 100,000 matching frames. The default is 8,192. The count and elapsed time cover the first through last retained timestamps. Only frames passing the DBC selection and applied trace filter take space. Widening a live filter includes future matches and cannot restore discarded traffic. The built-in snapshot can rebuild Trace from its fixed samples when you clear the trace expression.

**Follow** selects the newest arrival. Click a row or search to inspect a fixed event. **Pause view** freezes the visible history while acquisition and recording continue. **Resume view** returns to the latest traffic. Search by hex ID, consecutive payload bytes such as `0A FF`, or both. **Next** and **Previous** wrap within the retained history.

The table gives each event a number, timestamp in seconds and signed delta in microseconds from the previous displayed event. Yellow bytes differ from the previous retained frame for that bus, ID, standard or extended format and frame type. Select a row for active DBC values. **Copy raw** includes the bus, time, ID, format, length and payload.

**Bookmark** saves a reference to the selected event. Keep up to 64 in the **Bookmarks** menu. An expired reference explains that the row left the history. **Pin frame** holds a separate copy of one frame, which **Copy pin** can still copy after eviction.

[![The last TiltAngles frame in the demonstration selected in Trace with its timestamp, changed bytes and two decoded values](images/trace.png)](images/trace.png)

## Trace filters

To locate a frame without removing other events, [use Find and pin the result](guided-examples.md#compare-two-tiltangles-frames). To limit traffic, enter an expression at the top and choose **Apply filter**. **Clear** returns to all data frames. Invalid input leaves the previous filter active. The trace expression also limits recordings with **Follow filters**. The [Receive filter and saved selections](receive.md#save-and-reuse-filters) work independently.

For an exact match, enter three hex digits for a standard ID (`000` to `7FF`) or eight for an extended ID (`00000000` to `1FFFFFFF`). Keep the leading zeros and omit `0x`. A bare ID can match both data and remote frames of that format.

| Expression | What passes |
| --- | --- |
| `123` | Standard ID 123. |
| `00000123` | Extended ID 123. |
| `00080302 \| 00080102` | Either TiltAngles or GyroData in the example. |
| `123:7FF` | Any frame matching the low 11 bits, including extended and remote frames. |
| `123:C00007FF` | Standard data frames with ID 123. |
| `00000123:DFFFFFFF` | Extended data frames with ID 123. |
| `400~700` | Frames outside the masked range. |
| `0~0,#FFFFFFFF` | Only error events delivered by the backend. |

Use `|` for alternatives. For example, `can0,@brs,300:700 | can1,500:700` applies the bitrate-switching requirement only to the first branch. Within a branch, comma-separated ID rules use OR. Add `j` to require all of them. The combined expression allows up to 128 non-empty alternatives and 64 KiB of text.

**Save filter** stores a labelled expression. **Saved filters** combines checked entries with `|`. [Try it with the demonstration frames](guided-examples.md#filter-two-views-independently). If you move to another machine, check how [projects and workspaces handle interface names](workspace.md#choose-what-to-save).

See the [candump manual](https://manpages.debian.org/testing/can-utils/candump.1.en.html)
for ID, mask, inversion, error-mask and join semantics.

## Investigating a raw field

Select a data frame in **Trace**, or open the file viewer timeline and step to an event. Choose **Inspect bits…** to open a separate preview. No DBC is required. The grid shows the selected payload with DBC bit indices. Choose Intel or Motorola, then click both endpoints. For a 12-bit Intel example click bit 4 and bit 15. For a Motorola field beginning at bit 7, click bit 7 and bit 12. The sequence crosses from bit 0 to bit 15. You can also enter the start and width directly.

Set **Signed**, factor, offset and unit. The preview and lane use the selected layout for the same bus, ID and format. A live preview follows up to 8,192 matching trace samples until the connection changes. A file preview reads up to 100,000 matching events in the filtered selection. A short payload creates a gap. Choose **Learn noise** to dim bits that differ from the selected frame in any retained sample. **Clear mask** restores their appearance. Both actions leave the payload, plot and recording untouched.

Open a destination in the DBC editor, or start a new database there. Give the proposal a signal name and choose **Add to DBC editor…**. Overlaps or invalid layouts leave the editor unchanged. Review the unsaved signal and use **Save as…** to choose a file. Close and discard to cancel. Reopen the original capture with the saved DBC to check the values.
