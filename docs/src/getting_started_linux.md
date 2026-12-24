# Getting started on Linux

## Build and launch

Install stable Rust, Git LFS, a C toolchain, OpenGL development files and X11 or Wayland support. Native file dialogs use xdg-desktop-portal with a desktop-specific backend. For CAN interface management, install can-utils, iproute2 and polkit with a running authentication agent.

On Debian or Ubuntu, install the build and CAN tools, then run these commands from the repository root.

```sh
sudo apt install build-essential pkg-config git-lfs libxkbcommon-dev libwayland-dev libgl1-mesa-dev libudev-dev can-utils iproute2
git lfs pull
cargo build --release --locked
./target/release/cydervis
```

![CyderVis on startup](images/cydervis_opened.png)

## Connect to SocketCAN

On **Interface**, choose **Add interface…** and select a SocketCAN device or **Create virtual CAN**. Choose the bitrate for a physical device and click **Start**. Approve the interface operation in the system authentication dialog, then choose **Connect** on the running row.

If you already manage the adapter outside CyderVis, bring it up with `ip`. This example uses `can0` at 1 Mbit/s. Use the name and bitrate for your own network.

```sh
sudo ip link set can0 up type can bitrate 1000000
ip link show can0
```

CyderVis discovers active interfaces automatically. Continue to the [user guide](cydervis_user_guide.md) for decoding, recording or transmission.
