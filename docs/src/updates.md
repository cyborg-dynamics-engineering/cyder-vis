# Install and update CyderVis

## First installation

Pick the x86-64 executable for [Windows](getting_started_windows.md) or [Linux](getting_started_linux.md) on [GitHub Releases](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases). Save it to a writable directory. The adjacent `.sig` files are signatures for the updater. Only the executable launches CyderVis.

Before upgrading, back up your projects, DBCs and captures. Keep the previous executable until you have checked the [example dashboard](index.md#open-your-first-dashboard) and opened your own project. [Local preferences](support.md#local-files) are separate from the app.

## Updating CyderVis

Click the version number at the top right to open **CyderVis updates**.
The running version's release notes are available offline. For a fresh check,
click **Check now** or choose **Main menu → Check for updates…**.

Signed portable builds check GitHub at startup and daily while open. The
version button highlights when a newer stable release is available. Clear
**Check for updates automatically** to use manual checks only.

1. Review the release notes. **Remind me later** hides the alert for three days. **Skip this version** hides it until a newer version arrives.
2. Choose **Update now** to download the matching executable. CyderVis verifies its signature before replacing the installed copy. If this option is unavailable, use **View release on GitHub** or your usual installation method.
3. Choose **Restart now** or reopen CyderVis later. First stop recording, disconnect, finish MF4 and interface operations, and save or discard DBC edits. On Windows, stop any CAN servers started by CyderVis. Restarting clears receive history and unsaved transmit rows.

Source builds without a release key and managed installations support manual
checks. Administrators can set `CYDERVIS_MANAGED=1` before launch to disable
background checks and in-app installation.
