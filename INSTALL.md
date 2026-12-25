# Install CyderVis

The Rust desktop release targets **Windows x86-64** and **Linux x86-64**. Download the matching files from [GitHub Releases](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases). If the release list still shows only the older Godot app, [build from source](README.md#for-developers) or use an approved [Actions build](RELEASING.md#download-a-portable-build).

| System | Portable filename | Live interfaces |
| --- | --- | --- |
| [Windows](docs/src/getting_started_windows.md) | `cydervis-0.1.1-windows-x86_64.exe` | Classic CAN via a compatible protocol v1 canserver |
| [Linux](docs/src/getting_started_linux.md) | `cydervis-0.1.1-linux-x86_64` | SocketCAN, including virtual CAN and [CAN FD](docs/src/can-fd.md) on compatible links |

The Linux portable build targets the Ubuntu 24.04 runtime (glibc 2.39). Check your system with `getconf GNU_LIBC_VERSION`. For an older distribution, [build locally](docs/src/getting_started_linux.md#build-and-launch).

## Start without an adapter

1. Save the executable in a folder you can write to. For an Actions ZIP, extract it first and read `START-HERE.txt`. The `examples` folder contains the sample project, database and log. The `.sig` files on a signed release are detached updater signatures.
2. On Windows, open the `.exe`. On Linux, run `chmod +x cydervis-0.1.1-linux-x86_64` once and then `./cydervis-0.1.1-linux-x86_64`. Adjust the version if it differs.
3. Choose **Try dashboard example → Open**. If an interface is listed, disconnect and find the example in the top-left menu. Use single-bus mode. Confirm the **Simulated · Offline** status. [Follow a sample from the chart into Trace](docs/src/index.md#open-your-first-dashboard).
4. Open your own `.cydervis` project from the main menu. Keep the associated DBCs in their original relative locations. Save changes under a new name while testing an upgrade.

The offline viewer, editor and example do not require a CAN driver. For live use, follow the platform instructions above. Only transmit on an authorised isolated bench or a virtual interface.

## Upgrade or remove

Keep a backup of your projects, databases and recordings. A file exported with **Export portable copy** includes only the DBCs you selected. Captures, sidecars and machine preferences are separate.

Follow [Install and update](docs/src/updates.md) to update a signed portable build. To replace one manually, stop recording and transmission, disconnect, save changes, close the app and place the new executable in a separate folder. Verify your projects before deleting a previous build. To remove a portable copy, close it and delete its executable. [Local preferences and data](docs/src/support.md#local-files) remain on disk. On Linux, see [Linux dock icon](docs/src/support.md#linux-dock-icon) for the two Wayland integration files.
