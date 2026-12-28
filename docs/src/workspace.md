# Workspace and projects

Start disconnected to open a project, inspect a capture, edit a DBC or [try the dashboard demonstration](index.md#open-your-first-dashboard). You can also launch with `cydervis bench.cydervis`. Opening a project leaves its transmit rows disarmed.

## Choose what to save

| Main menu command | What you take with you |
| --- | --- |
| **Save project as…** | A `.cydervis` file for the focused bus. It refers to DBCs by relative path. Keep those files in place. |
| **Export portable copy** | A folder with `bench.cydervis` and the DBCs you choose. This is useful when only some files can be shared. |
| **Export workspace…** | One `.cyderworkspace` file with both bus sessions when enabled, every linked DBC, interface settings and the selected bus. |

All three preserve named dashboards, the active sheet, filter labels and selections, watchlists and transmit drafts for the included buses. To save measurements, [record a capture](record.md). Keep the capture files separately.

Projects remove local interface names from filter expressions. For example, `can0,123:7FF` becomes `123:7FF` on the adapter you choose. A workspace keeps `can0` in that expression. Check the name before using a workspace on a different machine.

[![Main menu with Load workspace, Export workspace, Open project, Save project as and Export portable copy](images/workspace-menu.png)](images/workspace-menu.png)

When testing a new version, keep the original project and its DBC files together. Older project plots open as dashboard charts. If a project used the retired IMU inspector, its tab and baseline are omitted when saving. Keep the original file if you need the baseline. Save under a new name before sharing the updated layout.

## Title bar

The title bar shows **Disconnected** until you connect to a CAN interface.
When connected, hover over the interface name to see the full name, bitrate
and bus load when available. Use **Disconnect** to end the connection or
**Stop recording** to finish a capture while staying connected.

- Open the three-line **Main menu** beside the app icon for **DBC settings**, file controls, **Open DBC tool…** and **MF4 viewer**.
- **Report an issue** opens the GitHub issue form in your browser. In a narrow window, look in the **Main menu**.
- Select **?** for **About CyderVis**. Use **Copy diagnostic information** to copy the version, platform and build commit when available. **Attribution**, **Fonts** and **Libraries** let you browse the credits and licences offline.

To use the operating system's window frame, set `CYDERVIS_TITLEBAR=system` before launching CyderVis.

## Arrange tabs

The [seven tabs](tabs.md) start in a single row. To see two views at once, drag a tab down into the workspace and release when **Split below** appears. You can also right-click a tab and choose **Split below**.

Drag the divider to resize the two panes. Drop more tabs anywhere in the other pane to move them into that group. For example, keep **Dashboard** above while switching between **Receive** and **Trace** below. Each group shows one view at a time. Choose **Merge tabs** or move the last tab out of a group to return to one pane.

[![Dashboard above Receive with the same pitch and roll values in both panes](images/dashboard-split.png)](images/dashboard-split.png)

[Watch how to split and merge the panes](guided-examples.md#match-a-gauge-to-a-message) or [try a second dashboard](guided-examples.md#try-a-second-dashboard) inside the same tab.

## Sharing a bench project

1. Load a DBC and set up the view, plots and recording options. Under **DBC → Message watchlists**, save the current message filter under a name. Add the raw or DBC transmit rows a colleague will need, including signal values and cycle times.
2. Choose **Save project as…** in the main menu. The version 1 `.cydervis` file stores relative DBC paths, version and a content fingerprint, watchlists and current selection, dashboard widgets and chart time spans, display formats, tab groups, window size and divider, recording scope and filters, heartbeat expectations, trigger settings and transmit templates.
3. For another workstation choose **Export portable copy**. Tick each DBC you want to share and choose a new folder. Send the project and the selected files together. An unchecked DBC remains a reference by file name. The export copies no captures or unrelated files. Local adapter identities, nicknames, interface prefixes and the recording folder stay on your machine. Candump rules apply to the interface explicitly chosen on the destination.
4. To reopen the project, disconnect and close the DBC filter. If two buses are enabled, export any setup you need from both buses before returning to **Single bus**. Choose **Open project…** and confirm replacing the current offline view and drafts. Recording, triggers and every send start inactive. Inspect the restored settings and deliberately choose an interface on this computer, even if a local adapter has the same nickname.

If a linked file is missing, invalid or changed, CyderVis opens the DBC tab with a warning. It disables the saved DBC transmit rows and skips dependent plots, signal thresholds and watchlists. Choose **Relink first DBC and reopen…** for the original definitions. To use revised definitions, review them and recreate the affected rows. Changing Windows and Linux line endings alone leaves the fingerprint unchanged. Malformed or unsupported projects leave the current session intact.

## Transfer a workspace

Try [reopening the sample two-bus workspace](guided-examples.md#reopen-a-two-bus-workspace) without any adapters. To transfer your own setup, follow the steps below.

> **Before sharing**, check that the recipient may see all linked DBCs and device details. An export can include the current setup form, previously imported presets and running interfaces, even ones you have not connected to. To choose individual DBCs, [export a portable project](#sharing-a-bench-project).

1. Resolve any missing or changed DBCs, then choose **Main menu → Export workspace…**. The file size limit is 64 MiB.
2. On the destination, save current work, stop individual and joint recordings, close the DBC filter and disconnect both buses. Choose **Main menu → Load workspace…**, select the file and confirm **Open**. You can also start CyderVis with `cydervis bench.cyderworkspace`.
3. Check the selected bus, tabs, dashboards and definitions. CyderVis validates both bus configurations before replacing the open session. It stores embedded DBCs under [local application data](support.md#local-files). It leaves sends disarmed and interfaces disconnected.
4. Review the [interface presets](interfaces.md#use-a-workspace-preset) and filter prefixes before connecting. To keep changes to both buses, **Export workspace…** again. **Save project as…** saves only the focused bus and can reference the local copies of the DBCs.

## Working with separate windows

The DBC editor, MF4 viewer, interface setup, message filters, DBC message
picker and Float32 calculator open in their own desktop windows. You can
move them to another monitor or switch tabs in CyderVis while they stay open.
Select a tool again to return to the same window.

Use the window's close button or **Escape** to dismiss a tool. Closing **DBC → Filter…**
without **Apply** keeps the previous selection. Checks in [Saved filters](receive.md#save-and-reuse-filters)
change the active view immediately. The DBC editor asks before
discarding unsaved changes, including when you close CyderVis.
