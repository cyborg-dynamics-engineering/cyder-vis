# Receive and display options

**Receive** answers “What did each ID send most recently?” New arrivals update the same row. To inspect every retained event, open [Trace](trace.md). To check whether a device has fallen silent, open [Timing](timing.md).

[![The Display menu beside GyroData, AccelData and TiltAngles, with frequency selected](images/receive-display.png)](images/receive-display.png)

## Read a row

Choose **Main menu → Try dashboard example → Open** and switch to **Receive**. Find **TiltAngles** in the **Message** column and read across the row.

| Column | How to read this example |
| --- | --- |
| **Time (s)** | The latest sample arrived at **12.000 seconds**. |
| **Frequency (Hz)** | The estimate is **50 samples per second**, or 20 ms between samples. |
| **CAN ID** | The eight hex digits in `0x00080302` identify an extended frame. Standard and extended frames with the same numeric ID have separate rows. |
| **Message** | The active DBC supplies the name **TiltAngles**. Hover over a long name to read it in full. |
| **Data / signals** | The DBC gives **pitch 10°** and **roll 20°**. Undecoded frames show bytes. FD and multiplexed frames can show both. |

The rate is a smoothed estimate. A first arrival may show **0 Hz** or **—** until there is an interval to measure. A status such as **Missing** in place of the rate means the payload may be stale. Check **Timing → Age** before relying on it.

## Change the display

Open **Display** or right-click a column heading. Set **CAN ID** and **Data** independently to **Hexadecimal** or **Decimal**. The Data setting changes raw bytes. Decoded signals retain the scaling and units in the DBC.

Under **Time**, choose **Period (ms)** to compare arrivals with a device's expected interval, or **Frequency (Hz)** for updates per second. This leaves **Time (s)** unchanged. Use **Main menu → Save project as…** to keep the formats.

## Save and reuse filters

The filter bars at the top of **Receive** and **Trace** accept the same [ID and candump expressions](trace.md#trace-filters). For example, use `123` for a standard ID, `00080302` for an extended ID or `00080302 | 00080102` for either of two extended IDs. Select **Apply filter** or press **Enter**. **Not applied** means the previous selection is still active.

- **Save filter** copies the text in the bar, even when it says **Not applied**. Enter a unique label and choose **Save**. Use **Saved filters → + New filter** for a blank form. Saving adds an unchecked entry.
- Click a label or checkbox to show matches for **any** checked expression. The selection changes immediately for the current tab. **Done** closes the window.
- Drag a grip to reorder the list. **Deselect all** clears the checks on this tab. **X** beside an entry deletes it from both lists. Applying a typed expression replaces this tab's checked selection.
- **Clear** in the filter bar removes this tab's expression. On Receive it reveals hidden rows. Live Trace keeps only the events that passed its filter.

[![Angles and Gyro checked in Saved filters for Receive](images/saved-filters.png)](images/saved-filters.png)

### What gets saved

You can store up to 128 entries. Labels have a limit of 80 characters and must be unique regardless of capitalisation. Each saved expression can contain up to 4,096 bytes.

- **Starting CyderVis normally** loads the local labels and expressions in their saved order, with no checks. In two-bus mode, edits to this local list appear on both buses. Deleting a checked entry can change the other bus's filter.
- **Opening a project or workspace with saved filters** restores its own list and checks for each tab. Save the project or export the workspace again to keep edits. Loading that list leaves your local `filters.json` intact.

### Which filters affect recording

| Where you filter | What changes |
| --- | --- |
| **Receive** | Hides rows in this table only. Dashboard, Trace, Timing and recordings continue unchanged. |
| **Trace** | Limits retained events and the trace side of **Follow filters** recording. |
| **DBC → Filter…** | Selects message types for incoming Receive, Dashboard and Trace data and the DBC side of **Follow filters**. |

**Record all** and triggered capture keep raw events independently of these filters. [Watch the filter list being reordered and try different selections](guided-examples.md#filter-two-views-independently).

## Plot or clear a value

- Click a signal name, such as **pitch**, to toggle a chart containing only that signal on the active [dashboard](dashboard.md). Existing gauges and charts with several signals stay in place.
- **Pause view** holds Receive, Dashboard and Trace together. **Resume view** returns to current data. Recording, Timing and transmission continue.
- Right-click a row and choose **Clear** for its ID, or choose **Clear all** to reset the table. This resets the corresponding rate estimates. Trace history and recording files remain available. Wait for new frames, or reload the offline example to restore its rows.

## Find a missing row

1. Check the interface in the title bar and choose **Resume view** if paused. Hover over the bus status or a drop warning to inspect [bus health](timing.md#bus-health-and-capture-integrity).
2. Choose **Clear** in the Receive filter bar. Check **DBC → Filter…**. Select the message by name, or tick **Non-Decoded Frames** if its ID has no definition. Choose **Apply** and wait for another frame.
3. In **Trace**, look for **RX** on the intended bus. A submitted write, an accepted write or a local echo can appear in Trace without updating Receive. For a Linux software-only test, use the [two ends of a virtual CAN pair](index.md#try-the-dashboard-on-linux).

[Match a gauge to a message](guided-examples.md#match-a-gauge-to-a-message) · [Save a watchlist](guided-examples.md#save-a-watchlist)
