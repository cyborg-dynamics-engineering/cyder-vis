# Tabs and controls

Use **Receive** for the last value of each CAN ID, **Dashboard** for changes over time and **Trace** for the individual frames behind a value. Select a screenshot to see it at full size.

The [local web app](cli.md#run-the-web-app) uses these same tabs. **Web · RX only** means sending is disarmed. Use [Transmit](transmit.md#transmitting-from-the-browser) to enable it for the connected adapter.

[Interface](#interface) · [Dashboard](#dashboard) · [Receive](#receive) · [Timing](#timing) · [Transmit](#transmit) · [DBC](#dbc) · [Trace](#trace)

## Shared controls

- To follow along without an adapter, save your work and choose **Main menu → Try dashboard example → Open**. This replaces the current offline view and transmit drafts.
- In the **Main menu** beside the logo, use **Open project…** or **Save project as…** for one project. **Export portable copy** includes selected DBCs. **Export workspace…** and **Load workspace…** transfer [both buses and their settings](workspace.md#transfer-a-workspace). **MF4 viewer** opens recordings and logs in a separate window.
- Right-click a tab and choose **Split below** to keep two views visible. Drag the divider to resize them. Drag tabs between panes or use **Move to lower tabs** and **Move to upper tabs**. **Merge tabs** returns to one row.
- **Pause view** on Dashboard, Receive or Trace freezes all three views for that bus. **Resume view** catches up. Timing checks, recording and scheduled sends continue.

> **Stop All TX** in the tab bar disarms CyderVis sends and clears queued work. A write already in progress can finish. **Stop recording** ends a capture. **Disconnect** ends the connection. Each control has a different effect.

[Choose what to save](workspace.md#choose-what-to-save) · [Try a split view](guided-examples.md#match-a-gauge-to-a-message) · [Open the sample workspace](guided-examples.md#reopen-a-two-bus-workspace)

## Interface

Choose which CAN interface to monitor. The disconnected start screen offers **Try dashboard example**, **Load workspace…**, **Open project…**, **MF4 viewer**, **Open DBC tool…** and **User manual**. If you see a list of interfaces or presets instead, use the **Main menu** for these tools.

The amber **Demonstration running** or **Demonstration paused** banner appears while the vehicle demo is loaded. Choose **Stop demonstration** to clear its samples and enable the connection controls. In the web app, click **Connect USB…** to choose an adapter. The fixed **Open snapshot** example does not generate a continuous stream.

[![Disconnected Interface tab on Linux with Add interface, Enable two buses and the offline tools](images/cydervis_opened.png)](images/cydervis_opened.png)

| Control | What it does |
| --- | --- |
| **Add interface…** | Choose an adapter and **Bitrate**. **Refresh** rescans devices. On Linux, **Create virtual CAN** makes a test bus. On Windows and macOS, select the **Driver** first. **Save name** stores a nickname for supported adapters. |
| **Workspace interfaces** | Choose an [imported preset](interfaces.md#use-a-workspace-preset) to fill in the setup window. Review the local device and bitrate before starting it. |
| **Start** / **Cancel** | Start the selected interface or leave setup. Hover over a disabled **Start** for the reason. |
| **Connect** / **Disconnect** | Begin or end monitoring on a running row. Check the mode, bitrate and estimated load here. Disconnect leaves the interface running. |
| **Stop** | Disconnect if needed and bring down that interface. Other applications may also use it. |
| **Enable two buses** | Choose **Bus 1** or **Bus 2** to work on that connection. **Select bus … for TX** explicitly targets sends. Switching focus disarms sends. |
| **Record both…** / **Stop joint recording** | Capture both channels in one raw MF4. **View both maps** supplies both sets of definitions to the file viewer. **Single bus** keeps the selected slot and discards the disconnected one. |

[Set up an adapter or follow two buses](interfaces.md) · [Try virtual CAN on Linux](index.md#try-the-dashboard-on-linux)

## Dashboard

Use **Sheet** to build an instrument panel and **Timeline** to measure the signals on it. A DBC supplies signal names, values and units.

[![Dashboard sheet with two charts, pitch and roll gauges, acceleration bar, gyro value and roll indicator](images/cydervis_dashboard.png)](images/cydervis_dashboard.png)

| Control | What it does |
| --- | --- |
| Dashboard name beside **Sheet** | Open **Dashboards** and select another layout. **+ New dashboard** starts an empty one. **Rename**, **Duplicate** and **Delete** act on the current dashboard. |
| **+ Add widget** / **+ Text** | Pick **Chart**, **Value**, **Gauge**, **Bar** or **Indicator**, then search by message, signal or ID. Text adds a heading or note. |
| **Grid**, **Snap**, **Home** | Set spacing, align widgets or return to the top left. Drag a header to move a widget, the lower-right corner to resize it, or the background to scroll. |
| **Edit** or right-click | Change labels, colours, source, decimals, range or threshold as appropriate. **Duplicate** copies a widget. **Remove** deletes it. Changes appear immediately. **Done** closes the editor. |
| **+ Overlay** / **+ Stacked row** | Share the current Y axis or add a separate one. **Auto Y** follows the data. Clear it to set limits. **Move** regroups a line, **×** removes it and **Time span** sets the duration for the whole chart. |
| Chart **Pause** / **Resume**, **−** / **+**, **Fit**, **Latest** | Freeze one chart, zoom or show the full 30-second window. Drag the plot to pan. **Latest** appears after panning. |
| Timeline **A**, **B**, **Clear cursors** | Click two samples to measure B minus A. Pick a cursor to replace it, or clear both. **Pan**, **Zoom** and **Fit** change the shared time axis. |
| **Show frame #…** | After clicking a sample on either view, open its source event in Trace if the event is still available. |

[Edit a chart](dashboard.md#combine-and-stack-signals) · [Measure two pitch peaks](guided-examples.md#measure-two-pitch-peaks)

## Receive

Read one latest row per ID and format. A matching DBC turns raw bytes into named signals. Check **Time (s)** for the last update and hover over the bus status for controller errors and drops.

[![Receive showing three messages at 50 Hz with the Display menu open to CAN ID, Data and Time](images/receive-display.png)](images/receive-display.png)

| Control | What it does |
| --- | --- |
| **Apply filter** / **Clear** | Show only matching rows or reveal hidden rows. **Save filter** names an expression. **Saved filters** lets you combine saved entries. Receive and Trace have independent selections. |
| **Display** or right-click a heading | Change **CAN ID** and raw **Data** independently between hexadecimal and decimal. **Time** switches the rate column between **Frequency (Hz)** and **Period (ms)**. |
| Signal name | Click a decoded name such as **pitch** to add or remove its standalone chart on Dashboard. |
| Right-click a row → **Clear** | Remove that ID and restart its rate estimate. **Clear all** resets every row. New arrivals repopulate the table. |

[Read the columns and diagnose missing rows](receive.md) · [Reorder and combine filters](guided-examples.md#filter-two-views-independently) · [Compare successive frames](guided-examples.md#compare-two-tiltangles-frames)

## Timing

Check whether a periodic message is arriving on schedule. Timing watches incoming data frames even when a DBC filter hides the ID. The fixed dashboard example leaves these controls disabled. The screenshot shows a [virtual CAN pair](index.md#try-the-dashboard-on-linux) after traffic stopped.

[![Timing showing 24 arrivals on cvmon and a Missing status after more than 500 ms of silence on extended ID 00080302](images/timing.png)](images/timing.png)

| Control | What it does |
| --- | --- |
| **CAN ID** / **ID (hex)**, **EXT** | Click a row's ID to edit it or enter one before it arrives. Select **EXT** for a 29-bit ID. |
| **Period**, **Timeout**, **Grace**, **Set** | Enter the expected interval, the silence that counts as missing and the wait for a first arrival, all in milliseconds. **Set** applies the rule. |
| **Event-driven** / **Use DBC** | Disable deadline checks for the ID or restore the DBC cycle time. Without a positive cycle time, the message is event-driven. |
| **Events** | Review recent timeouts and recoveries after a transition. The tab count includes **Never seen** and **Missing** IDs. Hover over **Arrivals** for classic and FD counts. |

[Interpret age, jitter and outages](timing.md) · [Capture a missing heartbeat](guided-examples.md#capture-a-missing-heartbeat)

## Transmit

Prepare raw frames or named DBC messages. You can edit drafts while disconnected. Before enabling **Send**, verify the bus, ID, format, data and cycle on a virtual interface or an authorised isolated bench.

[![Two disarmed Transmit rows for the same extended TiltAngles message, one with raw bytes and one with pitch and roll fields](images/transmit.png)](images/transmit.png)

| Control | What it does |
| --- | --- |
| **+ Add new** | Enter **CAN ID (hex)**, select **EXT** for an extended ID and enter up to eight bytes in **Data (hex)** for classic CAN. |
| **Add DBC message** | Choose a supported message from the loaded DBC. Its ID and format are fixed. Enter signal values and hover over a field to see its bounds. |
| **Cycle (ms)** and **Send** | Zero sends once per click. A positive cycle repeats until stopped. Clear **Send** to stop a row before editing. **Delete** removes the row. |
| **Float32 calculator** | Choose little-endian or big-endian encoding and **Copy hex bytes**. **Enter** and **Shift+Enter** move between editable rows in the same table column. |
| **CAN FD** | On a supported link, enter **Hex ID** and **Hex bytes**, check **Extended** and **BRS** as needed, then use **Arm once** and **Send FD** for a single frame. |

[Review transmission controls](transmit.md) · [Check FD support](can-fd.md) · [Prepare a message offline](guided-examples.md#prepare-a-message-offline)

## DBC

Choose how CyderVis interprets incoming frames. A DBC maps CAN IDs and payload bits to named messages and signals. The tab shows the active files, logical bus and selection count.

[![DBC tab with All messages and Tilt only watchlists, one of 39 message types selected and controls for the live map and offline editor](images/dbc-watchlists.png)](images/dbc-watchlists.png)

| Control | What it does |
| --- | --- |
| **Load DBC file…** / **Clear DBC** | Load definitions or return to raw frames. When connected or using multiple files, review and apply the change first. |
| **Filter…** | Use **Select all**, **Deselect all** or individual checkboxes. **Non-Decoded Frames** includes unmatched traffic. **Apply** changes the live selection. **Cancel** keeps it. |
| **Message watchlists** | Enter a name and choose **Save current selection**. Click a name to recall it or **Remove** to delete the list. Save the project to keep lists between sessions. |
| **Manage databases…** | Use **Add DBCs…**, **Relink…** or **Remove**, then assign each file to **Bus 1** or **Bus 2**. **Stage reload** reads the current files again for review. |
| **Validate files** | Resolve conflicting IDs by choosing a source or **Raw only**. **Cancel changes** abandons the draft. **Apply validated snapshot** stops sends, invalidates DBC transmit rows and clears decoded plots. Disarm triggered recording first. |
| **Use current map in file viewer** / **Open DBC tool…** | Give the viewer a copy of the current definitions or open the separate database editor. Save and load an edited file to use it for decoding. |

[Manage and edit databases](databases.md) · [Save a watchlist](guided-examples.md#save-a-watchlist)

## Trace

Inspect individual events in arrival order. Select a row to see decoded values. The time delta compares adjacent displayed events. Yellow bytes compare successive matching frames for that bus, ID, format and frame type.

[![Trace with frame 1803 selected at 12 seconds, its eight payload bytes and decoded pitch and roll](images/trace.png)](images/trace.png)

| Control | What it does |
| --- | --- |
| **Apply filter** / **Clear** | Limit the live history or admit future traffic again. **Save filter** and **Saved filters** share the [expression list](receive.md#save-and-reuse-filters) with Receive. Excluded live events leave the history. |
| **Follow** / **Capacity** | Track the newest event or click a row to stay on it. Set a limit of 1 to 100,000 matching frames while the view is running. Older rows expire. |
| **Find**, **Previous**, **Next** | Search retained events by hex ID, consecutive payload bytes or both. Search wraps and leaves the history intact. |
| **Inspect bits…** / **Copy raw** | Explore a payload's bit layout in a separate preview or copy the selected frame and its metadata. |
| **Bookmark** / **Bookmarks** | Save up to 64 references, jump to a retained event, **Remove bookmark** or **Clear bookmarks**. A reference expires with its row. |
| **Pin frame**, **Copy pin**, **Unpin** | Keep one independent copy for comparison, copy it to the clipboard or release it. |

### Recording and filters

Expand **Recording & filters** at the bottom of Trace. Scroll inside the panel to reach the trigger settings in a short pane.

[![Recording panel with App time, Record all, Raw frames and MF4 selected, and the collapsed Triggered recording section](images/recording-controls.png)](images/recording-controls.png)

- **Time origin** selects **System epoch**, **App time** or **Restart on recording**. The filter bar at the top of Trace stays available when this panel is collapsed.
- Choose **Recording folder…**, **Record all** or **Follow filters**, then **Raw frames**, **Decoded signals** or **Raw + decoded** and **MF4** or **CSV**. **Start recording** needs a connection. **Stop recording** finishes the files.
- **Triggered recording** buffers raw events independently. Set **Before**, **After**, **History**, **Keep** and **Auto rearm**. Choose **Bus state change**, **Missing heartbeat** or **Rising threshold** and **Arm triggered recording**. **Manual marker** can trigger a clip while armed. **Disarm** ends monitoring and finishes any open clip early.

[Search and inspect bits](trace.md) · [Record a capture](record.md) · [Replay a file](viewer.md)
