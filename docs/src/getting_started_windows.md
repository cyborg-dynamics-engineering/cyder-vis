# Getting started on Windows

## Build and launch

Install stable Rust, Visual Studio C++ Build Tools with a Windows SDK, and Git LFS. From the root of the CyderVis checkout, run the following in PowerShell.

```powershell
git lfs pull
cargo build --release --locked
.\target\release\cydervis.exe
```

You can copy the executable to another folder. The offline viewer and editor work without a CAN driver.

![CyderVis on startup](images/cydervis_opened.png)

## Connect a CAN adapter

Use a [Cyder CAN Utils](https://github.com/cyborg-dynamics-engineering/cyder-can-utils) build with service protocol v1 and support for `--name`, `--device` and `--list-adapters`. Older win-can-utils builds may lack these options. Put `canserver.exe` on `PATH` or set `CYDERVIS_CANSERVER` to its full path before launching CyderVis.

The Windows service supports live classic CAN. You can [inspect recorded CAN FD frames](cydervis_user_guide.md#can-fd) offline.

1. On **Interface**, select **Add interface…**.
2. Choose **gsusb**, **slcan** or **pcan**, select your adapter and set the bus bitrate.
3. Click **Start**. When the interface appears, choose **Connect**.

Alternatively, start an external service. For a single gsusb device on a 1 Mbit/s bus, run the following command.

```powershell
canserver gsusb --name can0 -b 1000000
```

Keep that service running and select **Connect** on the `can0` row. With multiple adapters, use `canserver gsusb --list-adapters` and supply `--device SERIAL/0` when starting the service.

See the [user guide](cydervis_user_guide.md) for adapter nicknames, filters, recording and transmission.
