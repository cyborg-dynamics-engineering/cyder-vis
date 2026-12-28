# Troubleshooting and support

Start by choosing **? → Copy diagnostic information**. This gives you the app version, platform and, for a build from GitHub Actions, the commit. The version button opens the bundled release notes even when you are offline.

## No readings

| What you see | What to check |
| --- | --- |
| No interfaces | Choose **Try dashboard example → Open** to check the display independently of CAN. For a live connection, follow [Windows](getting_started_windows.md), [macOS](getting_started_macos.md) or [Linux](getting_started_linux.md) setup. |
| An adapter is listed but cannot start | Check whether another service owns it. Refresh the adapter list. On Windows, check the driver, service version and the device selected in **Add interface…**. |
| Connected but no rows in Receive | Check the interface, bitrate and [bus health](timing.md#bus-health-and-capture-integrity). Resume a paused view. Choose **Clear** in the Receive filter bar and check the [DBC message selection](receive.md#find-a-missing-row). |
| Trace shows local echo but the gauges stay empty | Look for incoming **RX** frames. On Linux, [send from a separate virtual peer](index.md#try-the-dashboard-on-linux) to deliver them. |
| Receive works but Trace is empty | Choose **Clear** in the Trace filter bar. Wait for new traffic. Removing a filter does not restore evicted live rows. |
| Blank gauges after opening a project | A project stores the layout and DBC references. Measurements come from the active bus or the built-in example. Inspect the **DBC** tab for missing or changed files. |
| Missing CAN FD send controls | Check [CAN FD compatibility](can-fd.md). An interface may support FD reception without providing the bitrates and mode needed to send FD frames. |

## Files and windows

- **Project moved to another computer.** Keep the project and its databases together. If necessary, relink the original DBC from the **DBC** tab. Next time, [export a portable copy](workspace.md#sharing-a-bench-project).
- **Workspace export reports a changed DBC.** Check the file on the affected bus. If you intend to use the revised definitions, [stage and review the reload](databases.md#using-several-databases) before exporting again.
- **An edited database blocks a workspace import.** Move the edited file named in the warning to a safe location before retrying. CyderVis preserves edits to previously extracted DBCs.
- **Imported filters show no matches.** A workspace keeps interface names. Check for a prefix such as `can0,` that differs from the new device. Try **Clear** on the affected tab, then [apply a corrected expression](trace.md#trace-filters).
- **A saved filter is missing after a restart.** If you added it inside a project or workspace with its own list, save that file again and reopen it. The [local filter list](receive.md#what-gets-saved) loads separately.
- **Example was edited.** Move the modified copy out of the versioned example folder named in the error, then open the example again. Use **Save project as…** for experiments.
- **A recording seems short.** Preserve the data and its companion files. Look for the final record, scope changes and drop counters in the [capture summary](record.md). Check **Follow filters** and whether the trigger window covered the event.
- **File picker will not open on Linux.** Check that the desktop has a working xdg-desktop-portal backend. To use the operating system's window decorations, launch with `CYDERVIS_TITLEBAR=system`.
- **No in-app update button.** [Check the installation type](updates.md). Builds without an embedded update key can still open the release page.

## Local files

CyderVis keeps local files under `%APPDATA%\CyderVis` on Windows, `~/Library/Application Support/CyderVis` on macOS and `$XDG_DATA_HOME/cydervis` on Linux, normally `~/.local/share/cydervis`.

| File or directory | Purpose |
| --- | --- |
| `adapter_preferences.json` | Saved adapter choices and nicknames |
| `filters.json` | Saved filter expressions shared by Receive and Trace |
| `workspaces/` | Local copies of databases from imported workspaces |
| `updates.json` | Update preferences and reminder state |
| `examples/<version>/` | Example dashboard and DBC written when you open the built-in example |
| `canserver_<name>.log` | Diagnostics for a Windows or macOS server started by CyderVis |

The recording folder and project destinations are chosen separately. Back up your own data before moving or removing any files.

### Linux dock icon

Wayland matches the main window and tool windows to `cydervis.desktop`. When no launcher is installed, opening the desktop app saves the logo as `cydervis/icon.png` and an unlisted entry as `applications/cydervis.desktop` under `$XDG_DATA_HOME` (usually `~/.local/share`). The entry points to the current executable. The command-line recorder and comparison tools leave desktop settings alone.

If you maintain your own launcher, name it `cydervis.desktop` and check its `Icon` path. When removing a portable copy, you can remove the generated entry marked `X-CyderVis-Generated=true` and the saved icon.

## Get help

Choose **Report an issue** in the title bar or main menu. Send the smallest reproducible example, the affected feature and the expected result. Check logs, DBCs, projects and screenshots for identifying details before sharing. See [support](https://github.com/cyborg-dynamics-engineering/cyder-vis/blob/main/SUPPORT.md) for what to include and [security reporting](https://github.com/cyborg-dynamics-engineering/cyder-vis/blob/main/SECURITY.md) for a private report.

Use **?** to read the licence, attribution, fonts and bundled library notices offline.
