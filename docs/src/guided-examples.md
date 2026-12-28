# Guided examples

Start with the built-in motion snapshot on Windows or Linux. The first seven exercises use only the app. The [workspace exercise](#reopen-a-two-bus-workspace) includes a sample file. Only the [heartbeat exercise](#capture-a-missing-heartbeat) needs live traffic, supplied by two virtual interfaces on Linux.

**Start or reset the snapshot.** Save any work you want to keep, close the message filter and disconnect. On **Interface**, choose **Open snapshot** and confirm if prompted. **Try dashboard example** opens the continuously updating vehicle instead. Look for **Demonstration · Offline**. Opening the example replaces the current dashboard and transmit drafts. Opening a saved project restores the layout without the 12 seconds of samples.

[Match a gauge](#match-a-gauge-to-a-message) · [Duplicate a dashboard](#try-a-second-dashboard) · [Measure peaks](#measure-two-pitch-peaks) · [Compare frames](#compare-two-tiltangles-frames) · [Reuse filters](#filter-two-views-independently) · [Draft a message](#prepare-a-message-offline) · [Save a watchlist](#save-a-watchlist) · [Reopen two buses](#reopen-a-two-bus-workspace) · [Capture a timeout](#capture-a-missing-heartbeat)

## Match a gauge to a message

Find out which frame supplies the two gauges and how often it arrives.

1. On **Dashboard → Sheet**, read **Pitch** and **Roll**. The final values are **10°** and **20°**. **Positive roll** is on.
2. Drag the **Receive** tab down over the dashboard. Release when **Split below** appears. You can also right-click **Receive → Split below**. Drag the divider until the three rows fit.
3. In the lower pane, find **TiltAngles** at `0x00080302`. Its **pitch** and **roll** match the gauges. The other rows carry angular velocity and acceleration.
4. Choose **Display → Time → Period (ms)** in Receive. Each **50 Hz** reading becomes **20.0 ms**. The timestamp stays at **12.000 s** because the snapshot is stationary.
5. Choose **Merge tabs** in the lower pane to restore one tab row.

<details>
<summary>Watch the split, resize and merge gestures (9-second GIF)</summary>

[![Dragging Receive below Dashboard, moving the divider down to reveal both charts, then selecting Merge tabs](images/split-tabs.gif)](images/split-tabs.gif)

</details>

## Try a second dashboard

Keep the original 12-second view and make a second layout for the last five seconds.

1. On **Dashboard**, click the name beside **Sheet** to open **Dashboards**. Choose **Duplicate** in the side panel. Enter `Pitch study` and choose **Save**.
2. On the copy, choose **Edit** on **Attitude & angular velocity**. Click **Time span**, enter `5` and press **Enter**. Scroll down in the editor if necessary and choose **Done**.
3. Check the time axis. Both rows now run from **7.000 s** to **12.000 s**. Open **Pitch study** beside **Sheet** and select the original dashboard. Its upper chart still starts at **0.000 s**.
4. To keep both layouts, choose **Main menu → Save project as…** and give the project a new name.

[![The Dashboards panel shows the original layout and Pitch study with a five-second chart from 7 to 12 seconds](images/dashboards.png)](images/dashboards.png)

## Measure two pitch peaks

How long does one swing take? Measure it on the shared time axis and check one peak against the raw data.

1. Choose **Dashboard → Timeline**, then **Fit** and **Clear cursors**. The 12-second snapshot occupies the right side of the 30-second window.
2. Find the **pitch** lane for `0x00080302`. Click the first crest for **A** and the next crest for **B**. Use two separate clicks on the same lane.
3. Look for **Δt** around **5,240 ms** and two values near **28 degrees**. A small difference is normal because each click snaps to a retained sample. Choose **A** or **B** to adjust one point.
4. Choose **Show frame #…**. In **Trace**, check that the selected row is extended ID `00080302` and the decoded pitch matches the selected peak. In the demonstration the second click lands on **#1212** at **8.060 s**. A nearby sample will have a different frame number.

<details>
<summary>Watch both cursor placements and the jump to Trace (8-second GIF)</summary>

[![Setting A and B on successive pitch peaks shows a 5,240 ms difference. Show frame opens Trace at event 1212.](images/pitch-peaks.gif)](images/pitch-peaks.gif)

</details>

If the row has expired or been filtered out, reopen the example. For live data, [record raw frames](record.md#recording-csv-or-mf4) when every sample matters.

## Compare two TiltAngles frames

Check the **20 ms** period from Receive without changing any filters.

1. Open **Trace** and check **Follow** to select the last event, **#1803**. If you see fewer than **1,803 frames**, reload the snapshot.
2. Choose **Pin frame**. The pinned copy shows **12.000000 s** and `00 00 20 41 00 00 A0 41`.
3. Under **Find**, enter `00080302` in **ID (hex)**. Leave **Payload bytes** empty. Choose **Previous**. The selection moves to **#1800** at **11.980000 s**. Pitch was about **9.568°**.
4. Subtract the two times. The same ID arrived **0.020 s** apart. The row's own Δ can read **+0 µs** because it compares the preceding displayed event, a different message with the same timestamp.
5. Choose **Next** to return to **#1803**, then **Unpin**. **Find** kept the full history. Filtering a live trace discards excluded rows.

[![Trace comparing the pinned final TiltAngles frame at 12 seconds to the previous match at 11.98 seconds](images/trace-pin.png)](images/trace-pin.png)

## Filter two views independently

Show two message types in Receive while keeping just one in Trace. Use the snapshot with all three IDs visible.

1. In **Receive**, enter `00080302` in the top field and choose **Apply filter**. Only **TiltAngles** remains. Choose **Save filter**, enter `Angles` as the label and choose **Save**.
2. In the same window, choose **+ New filter**. Give it the label `Gyro` and expression `00080102`. Choose **Save**. If either label already exists, reuse the matching entry or pick another name.
3. Check **Angles** and **Gyro**. Drag the six-dot grip beside **Gyro** above **Angles**, then choose **Done**. Receive shows **2 of 3 IDs**. The expression reads `00080102 | 00080302`.
4. Open **Trace**. All **1,803 frames** are still present. Open **Saved filters**. **Gyro** is first and both entries are unchecked. Check only **Angles** and choose **Done**. The count drops to **601 frames**. Receive still shows two IDs.
5. Choose **Clear** in the filter bar on each tab. The built-in example can rebuild all 1,803 events. On a live bus, widening the trace filter admits future events only. **Clear all** in Receive resets the table, so use the filter bar's **Clear** here.

<details>
<summary>Watch the filters move and the two selections take effect (12-second GIF)</summary>

[![Reordering Gyro above Angles, showing two IDs in Receive, then selecting only Angles in Trace for 601 frames](images/filter-views.gif)](images/filter-views.gif)

</details>

## Prepare a message offline

Reconstruct the last pair of gauge values in two ways. Stay **Demonstration · Offline** and leave **Send** unchecked throughout.

1. Open **Transmit → Float32 calculator**. Select **Little-endian**. Enter `10` and then `20`. The byte groups are `00 00 20 41` and `00 00 a0 41`. Close the calculator.
2. Choose **+ Add new**, leave **Cycle (ms)** at `0`, tick **EXT** and enter `00080302` in **CAN ID (hex)**. Put the pitch bytes first and the roll bytes second in **Data (hex)**.
3. Choose **Add DBC message → TiltAngles**. Enter `10` for **pitch** and `20` for **roll**. The DBC fixes the ID and selects **EXT**. The leading zeroes may be omitted.
4. Compare the raw draft with **Trace → Follow** at **#1803**. The eight bytes match. In **Transmit**, choose **Delete** for each draft when you finish.

[![Raw payload and DBC fields for the same pitch and roll values, with both Send checkboxes disabled](images/transmit.png)](images/transmit.png)

## Save a watchlist

Use a DBC watchlist to keep a selection of message types. Compare its effect on both tabs with the independent filters above.

1. With a fresh snapshot, open **DBC → Message watchlists**. Enter `All messages` and choose **Save current selection**.
2. Choose **Filter… → Deselect all**. Scroll to **TiltAngles**, check it, leave **Non-Decoded Frames** clear and choose **Apply**.
3. Check the selection count on **DBC**. It should say **1 of 39 message types selected**. Save this selection as `Tilt only`. **Receive** now shows one row and **Trace** shows **601 frames**.
4. On **DBC**, click **All messages**. The count returns to **39 of 39**. The example rebuilds all **1,803 frames** in Trace. Receive still has only **TiltAngles** because it needs new arrivals to repopulate the other rows.
5. Choose **Main menu → Save project as…** with a new name to keep both lists. Reopen the built-in example to restore all three Receive rows. On a live bus, excluded frames cannot be recovered from Trace.

[See the two saved lists on the DBC tab](tabs.md#dbc) · [Share a project and its DBC](workspace.md#sharing-a-bench-project)

## Reopen a two-bus workspace

<a href="examples/two-bus.cyderworkspace" download>Download two-bus.cyderworkspace</a> to try a setup with the motion DBC, two dashboards on Bus 1 and the filters from the earlier exercise. If you are reading a local copy of the manual, the file is already in the `examples` folder beside this page.

1. Save your current work. Stop any recording, disconnect both buses and close the DBC filter. Choose **Main menu → Load workspace…**, select `two-bus.cyderworkspace` and confirm **Open**.
2. Look for **Bus 2** and **Timing** selected. Both buses say **offline**. The transmit count is **0 cyclic**.
3. Select **Bus 1**. Its **Dashboard** tab opens with **Pitch study** active. Click its name to see **Dashboard 1** as well. The upper chart spans five seconds on the copy and twelve on the original. The plots are empty because the workspace saves settings and definitions. Measurements come from a capture or a live connection.
4. On Bus 1, check **Receive → Saved filters**. Both **Gyro** and **Angles** are checked. Choose **Done**, then open **Trace → Saved filters**. Only **Angles** is checked. Switch to Bus 2 after closing the window. Its filters are unchecked.

[![Reopened workspace with both buses offline and the five-second Pitch study dashboard selected on Bus 1](images/workspace-loaded.png)](images/workspace-loaded.png)

### Save a change and check it

1. On **Bus 1 → Dashboard**, select **Pitch study**. Open the dashboard list again, choose **Rename**, enter `Bench pitch` and choose **Save**.
2. Select **Bus 2 → Timing**. Choose **Main menu → Export workspace…** and use a new name such as `bench-pitch.cyderworkspace`. If your computer has running adapters, the export can include their details. [Review what a workspace contains](workspace.md#choose-what-to-save) before sharing it.
3. Load your new file. Check that Bus 2 opens on Timing and that **Bench pitch** is available on Bus 1. **Dashboard 1** should still have its original name.
4. Before the next exercise, select **Bus 1** and choose **Single bus**. This discards the other slot from the open session. Choose **Open snapshot** to get the demonstration data again.

## Capture a missing heartbeat

**Linux only.** Use the [virtual CAN pair exercise](index.md#try-the-dashboard-on-linux) first, including its two test frames. Leave CyderVis connected to **cvmon**. The commands below use only its newly created **cvsend** peer. Keep the terminal open.

### Set the deadline

1. Open **Timing** and click the ID `0x00080302`. Check **EXT**. Set **Period** to `150`, **Timeout** to `500` and **Grace** to `3000` ms. Choose **Set**.
2. Wait for **Missing** before arming. The earlier test frames have stopped. The next arrival will restore the heartbeat, ready for a new timeout.
3. On **Trace**, expand **Recording & filters** and choose a writable **Recording folder…**. Expand **Triggered recording**. Scroll within this panel if necessary.
4. Set **Before** and **After** to `1500` ms each. Leave **History** at 50,000 frames and clear **Auto rearm**. Select only **Missing heartbeat**, tick **Extended** and enter `00080302`. Choose **Arm triggered recording**. This capture works independently of **Start recording**.

[![Trigger settings for a one-off clip with 1,500 ms before and after a missing extended 00080302 heartbeat](images/heartbeat-trigger.png)](images/heartbeat-trigger.png)

### Create a gap

Return to **Timing**. Run this entire block in Bash. Each burst sends 12 frames roughly 100 ms apart. The extra 900 ms pause between bursts exceeds the timeout.

```bash
for i in {1..12}; do
    cansend cvsend 00080302#00002041000070C1
    sleep 0.1
done
sleep 0.9
for i in {1..12}; do
    cansend cvsend 00080302#0000A0C00000A041
    sleep 0.1
done
```

### Check the result

1. **Arrivals** should increase by 24. Open **Events** and find a **Timeout** during the gap followed by **Recovery** when the second burst starts. **Missing** returns once the second burst stops.
2. Wait for the clip to finish. Keep the raw `.mf4` and its `.trigger.json` together. Choose **Main menu → MF4 viewer → Open MF4…** and expand **Incident details**. Look for the timeout and recovery in a three-second window. Only frames inside that window belong to the clip.
3. If no clip appears, check for **RX** events on **cvmon** in Trace. Check that the ID and extended format match in both Timing and Triggered recording. If needed, disarm, wait for **Missing**, arm again and rerun the block.
4. When done, disarm if still armed. Select the ID in **Timing** and choose **Use DBC** to remove the override. [Disconnect and remove the virtual pair](index.md#remove-the-virtual-pair).
