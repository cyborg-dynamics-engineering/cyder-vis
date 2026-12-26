# Getting started on Linux

## Install CyderVis

Download the [Debian package](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.2.0/cydervis-0.2.0-linux-x86_64.deb) on Ubuntu 24.04 or a compatible x86-64 distribution. In the download directory run the following command.

```sh
sudo apt install ./cydervis-0.2.0-linux-x86_64.deb
```

Open **CyderVis** in the applications menu or run `cydervis`. The package registers project and workspace files with the desktop. To upgrade, install the newer package with APT. To uninstall, run `sudo apt remove cydervis`.

## Run a portable build

The portable release targets Ubuntu 24.04 with glibc 2.39 or a compatible newer system. Run `getconf GNU_LIBC_VERSION` to check your version. If the executable reports a missing `GLIBC_2.39`, [build from source](#build-and-launch) on the machine you intend to use.

Download the Linux x86-64 executable from [Releases](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases) into a writable folder. In that folder, make the file executable and open it. Match the filename to the version you downloaded.

```sh
chmod +x cydervis-0.2.0-linux-x86_64
./cydervis-0.2.0-linux-x86_64
```

Use **Try dashboard example → Open** for the [offline dashboard](index.md#open-your-first-dashboard). The dashboard, DBC editor and MF4 viewer work without a CAN interface. If a file chooser fails to appear, check the desktop portal and its backend for your desktop environment.

[![Disconnected Interface tab with offline tools and the dashboard example](images/cydervis_opened.png)](images/cydervis_opened.png)

## Build and launch

Install stable Rust, Git LFS, a C toolchain, OpenGL development files and X11 or Wayland support. Native file dialogs use xdg-desktop-portal with a desktop-specific backend. For CAN interface management, install can-utils, iproute2 and polkit with a running authentication agent.

On Debian or Ubuntu, install the build and CAN tools, then run these commands from the repository root.

```sh
sudo apt install build-essential pkg-config git-lfs libxkbcommon-dev libwayland-dev libgl1-mesa-dev libudev-dev can-utils iproute2
git lfs pull
cargo build --release --locked
./target/release/cydervis
```

## Connect to SocketCAN

Install **can-utils** and **iproute2** from your distribution. Interface changes also need polkit and a running authentication agent. On Debian or Ubuntu, the arrow beside `sudo apt install can-utils` opens a terminal with the command filled in. Review it and press Enter to run it. If your terminal is unsupported, paste the command into a terminal yourself. Restart CyderVis after installation.

On **Interface**, choose **Add interface…** and select a SocketCAN device or **Create virtual CAN**. Choose the bitrate for a physical device and click **Start**. If the system asks for authentication, one approval covers the start operation. Then choose **Connect** on the running row.

If you already manage the adapter outside CyderVis, bring it up with `ip`. This example uses `can0` at 1 Mbit/s. Use the name and bitrate for your own network.

```sh
sudo ip link set can0 up type can bitrate 1000000
ip link show can0
```

CyderVis discovers active interfaces automatically. Continue to the [user guide](cydervis_user_guide.md) for decoding, recording or transmission.
