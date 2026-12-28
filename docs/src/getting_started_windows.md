# Getting started on Windows

## Install CyderVis

Download [Windows Setup](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.2.1/cydervis-0.2.1-windows-x86_64-setup.exe), run it and open **CyderVis** from Start. Setup installs for the current user and registers projects and workspaces in **Open with**. The desktop shortcut is optional. Windows may report an unknown publisher. See the [verification guide](https://github.com/cyborg-dynamics-engineering/cyder-vis/blob/main/INSTALL.md#check-a-download). Remove it through **Settings → Apps → Installed apps**.

## Run a portable build

Download the Windows x86-64 executable from [Releases](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases). Save it in a writable folder, extract it first if it came in a ZIP, then double-click the `.exe`. You can open the [dashboard example](index.md#open-your-first-dashboard), MF4 viewer or DBC editor without installing a driver.

If you downloaded a portable build, skip to [Connect a CAN adapter](#connect-a-can-adapter) for live traffic.

## Build and launch

Install stable Rust, Visual Studio C++ Build Tools with a Windows SDK, Python 3 and Git LFS. The build uses the SDK resource compiler to embed the company icon and the version from `Cargo.toml`. From the root of the CyderVis checkout, run the following in PowerShell.

```powershell
git lfs pull
$env:CYDERVIS_BUNDLED_CANSERVER = Join-Path $PWD "target\helper\canserver.exe"
python packaging/build-canserver.py $env:CYDERVIS_BUNDLED_CANSERVER
cargo build --release --locked
.\target\release\cydervis.exe
```

## Connect a CAN adapter

Windows Setup and the portable download include `canserver.exe`. CyderVis runs its own copy when you scan or start an adapter. You may still need the USB driver for your adapter or PCAN-Basic for PEAK devices. See [external overrides](interfaces.md#external-canserver-override) for development builds.

The Windows service supports live classic CAN. You can [inspect recorded CAN FD frames](can-fd.md) offline.

1. On **Interface**, select **Add interface…**.
2. Choose **gsusb**, **slcan** or **pcan**, select your adapter and set the bus bitrate.
3. Click **Start**. When the interface appears, choose **Connect**.

Alternatively, start an external service. For a single gsusb device on a 1 Mbit/s bus, run the following command.

```powershell
& "$env:LOCALAPPDATA\Programs\CyderVis\cydervis.exe" canserver gsusb --name can0 -b 1000000
```

Keep that service running and select **Connect** on the `can0` row. With multiple adapters, use `cydervis.exe canserver gsusb --list-adapters` and supply `--device SERIAL/0` when starting the service.

See the [user guide](cydervis_user_guide.md) for adapter nicknames, filters, recording and transmission.
