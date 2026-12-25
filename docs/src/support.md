# Troubleshooting and support

Start by choosing **? → Copy diagnostic information**. This gives you the app version, platform and, for a build from GitHub Actions, the commit. The version button opens the bundled release notes even when you are offline.

## No readings

| What you see | What to check |
| --- | --- |
| No interfaces | Choose **Try dashboard example → Open** to check the display independently of CAN. For a live connection, follow [Windows](getting_started_windows.md) or [Linux](getting_started_linux.md) setup. |
| An adapter is listed but cannot start | Check whether another service owns it. Refresh the adapter list. On Windows, check the driver, service version and the device selected in **Add interface…**. |
| Connected but no rows in Receive | Check the selected interface, bitrate, [bus health](timing.md#bus-health-and-capture-integrity) and whether **Pause view** is active. Check the DBC message selection. The trace expression affects Trace separately. |
| Receive works but Trace is empty | Clear the candump filter and select **Apply filter**. Wait for new traffic. Removing a filter does not restore evicted rows. |
| Blank gauges after opening a project | A project stores the layout and DBC references. Measurements come from the active bus or the built-in example. Inspect the **DBC** tab for missing or changed files. |
| Missing CAN FD send controls | Check [CAN FD compatibility](can-fd.md). An interface may support FD reception without providing the bitrates and mode needed to send FD frames. |

## Files and windows

- **Project moved to another computer.** Keep the project and its databases together. If necessary, relink the original DBC from the **DBC** tab. Next time, [export a portable copy](workspace.md#sharing-a-bench-project).
- **Example was edited.** Move the modified copy out of the versioned example folder named in the error, then open the example again. Use **Save project as…** for experiments.
- **A recording seems short.** Preserve the data and its companion files. Look for the final record, scope changes and drop counters in the [capture summary](record.md). Check **Follow filters** and whether the trigger window covered the event.
- **File picker will not open on Linux.** Check that the desktop has a working xdg-desktop-portal backend. To use the operating system's window decorations, launch with `CYDERVIS_TITLEBAR=system`.
- **No in-app update button.** [Check the installation type](updates.md). Builds without an embedded update key can still open the release page.

## Local files

CyderVis keeps local files under `%APPDATA%\CyderVis` on Windows and `$XDG_DATA_HOME/cydervis` on Linux, normally `~/.local/share/cydervis`.

| File or directory | Purpose |
| --- | --- |
| `adapter_preferences.json` | Saved adapter choices and nicknames |
| `updates.json` | Update preferences and reminder state |
| `examples/<version>/` | Example dashboard and DBC written when you open the built-in example |
| `canserver_<name>.log` | Diagnostics for a Windows service started by CyderVis |

The recording folder and project destinations are chosen separately. Back up your own data before moving or removing any files.

### Linux dock icon

Wayland matches the main window and tool windows to `cydervis.desktop`. When no launcher is installed, opening the desktop app saves the logo as `cydervis/icon.png` and an unlisted entry as `applications/cydervis.desktop` under `$XDG_DATA_HOME` (usually `~/.local/share`). The entry points to the current executable. The command-line recorder and comparison tools leave desktop settings alone.

If you maintain your own launcher, name it `cydervis.desktop` and check its `Icon` path. When removing a portable copy, you can remove the generated entry marked `X-CyderVis-Generated=true` and the saved icon.

## Get help

Choose **Report an issue** in the title bar or main menu. Send the smallest reproducible example, the affected feature and the expected result. Check logs, DBCs, projects and screenshots for identifying details before sharing. See [support](https://github.com/cyborg-dynamics-engineering/cyder-vis/blob/main/SUPPORT.md) for what to include and [security reporting](https://github.com/cyborg-dynamics-engineering/cyder-vis/blob/main/SECURITY.md) for a private report.

Use **?** to read the licence, attribution, fonts and bundled library notices offline.
