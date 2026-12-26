# Dashboard and charts

## Dashboard

Open **Dashboard → Sheet** and choose **+ Add widget**. Select a display and search the loaded DBC by message, signal or CAN ID. Choose a signal to place the widget. You can also click a signal name in [Receive](receive.md) to toggle a standalone chart on the active dashboard. For a [populated example](index.md#open-your-first-dashboard), choose **Try dashboard example → Open**.

- **Chart** shows history. **Value** shows the latest number. **Gauge** and **Bar** show a value within a range. **Indicator** lights up at or above a threshold.
- Choose **+ Text** for a heading or note. Use **Edit** or right-click a widget to change labels, colors, signal and display settings. Changes appear as you edit. You can also duplicate or remove the widget.
- Drag a widget by its header and resize with the bottom right corner. Drag the sheet background or use the scrollbars to move around. **Home** returns to the top left. Set **Grid** to change the spacing between dots. **Snap** aligns moves and resizes to that grid.
- Choose **Save project as…** in the main menu to keep your dashboard and tab groups. Older projects open each saved plot as a chart.

### Keep two layouts for one bus

Click the dashboard name next to **Sheet** to open **Dashboards**. Choose **+ New dashboard** for a blank layout or **Duplicate** to copy the current widgets. Enter a name of up to 64 characters and choose **Save**. Names must be unique even when the capitalisation differs.

Click a name to switch layouts. Hover to check its full name and widget count. **Rename** and **Delete** act on the selected dashboard. Deleting removes all its widgets and requires confirmation. You can keep 1 to 32 dashboards per bus. Press **Escape** to close the list.

Each dashboard has its own grid, widgets and scroll position. Signals keep accumulating history while another dashboard is visible. **Timeline** and the signal colours in **Receive** follow the selected dashboard. **Save project as…** keeps the dashboards and active selection for this bus. [Export a workspace](workspace.md#transfer-a-workspace) to keep both buses.

[Try the five-second chart exercise](guided-examples.md#try-a-second-dashboard) to compare two layouts.

### Combine and stack signals

All rows in a chart share its time axis. Choose **Edit** on a chart, then **+ Overlay** to add a signal on the same Y axis, or **+ Stacked row** to start a separate Y axis below. For example, overlay pitch and roll on the top row and stack gyro data beneath them. Use **Move** to regroup signals and clear **Auto Y** to set limits for one row.

Each chart has its own **Pause**, zoom and **Fit** controls. Drag inside a graph to pan, then choose **Latest** to return to the end of its history. Choose **Edit** to enter a **Time span** from 0.01 to 30 seconds. **Pause view** freezes Receive, Dashboard and Trace together. Acquisition and recording continue.

[![Editing a chart with pitch and roll overlaid in row 1 and a separate gyro scale in row 2](images/chart-editor.png)](images/chart-editor.png)

### Inspect history

**Timeline** brings the dashboard signals together for cursor measurements. The live plots retain 30 seconds of high and low samples from each 10 ms interval. Intermediate samples may be missing.

Hover to inspect a sample. Click twice to set **A** and **B**. Each cursor snaps to a retained sample and shows its value, unit and time. Read the signed time difference and, for matching units, the value difference. Choose **A** or **B** to replace a specific cursor. Drag a lane to pan or use **Pan**, **Zoom** and **Fit**. Red lines mark gaps, including intervals over three times the typical spacing. Spacing is a display heuristic for irregular signals.

Select a trace row and switch to **Dashboard → Timeline** to position the time cursor. Live lanes use app time. Click a sample on the sheet or timeline, then **Show frame** to return to its trace event. Filtered or expired history may leave a sample without an available source.

[Measure two pitch peaks and watch the jump to Trace](guided-examples.md#measure-two-pitch-peaks).
