# CyderVis

CyderVis is a Rust desktop application for inspecting CAN buses on Windows and Linux. It receives and transmits classic CAN frames, decodes DBC signals, plots data, and records CSV or MF4. The DBC editor and MF4 viewer work offline.

![CyderVis plotting simulated IMU data](docs/src/images/cydervis_plotting.png)

## Build and run

Install stable Rust and Git LFS. Windows builds use the MSVC toolchain with the C++ Build Tools and Windows SDK. Linux builds use a C toolchain, OpenGL and X11 or Wayland. Native Linux file dialogs use a desktop portal.

```sh
git lfs pull
cargo run --release --locked
```

For development, run `cargo run --locked` or `just run`. Build a standalone release with `cargo build --release --locked`. The executable is `target/release/cydervis.exe` on Windows or `target/release/cydervis` on Linux. Both icons are embedded.

For live traffic, see [Windows setup](docs/src/getting_started_windows.md) for win-can-utils or [Linux setup](docs/src/getting_started_linux.md) for SocketCAN. Open **Interface** to connect. Load a database in **DBC** while disconnected and select signal names in the receive table to plot them.

Read the [user guide](docs/src/cydervis_user_guide.md) or [published documentation](https://cyborg-dynamics-engineering.github.io/cyder-vis/). The [IMU database](examples/imu.dbc) and [MF4 captures](tests/mf4) provide examples.

## Development

- [Desktop application](src/app.rs) uses egui and eframe with the Glow renderer. The receive table draws visible rows, and plots retain a rolling 30 seconds.
- [CAN engine](src/engine.rs) handles transport, timestamps, filtering and recording on a Tokio worker. The [scheduler](src/can_io.rs) handles cyclic transmission independently of UI refresh.
- [DBC tools](src/dbc_tool.rs) edit raw or structured definitions. [Recording](src/recording.rs) includes a native MDF 4 writer and a paged background reader.
- Run `cargo test --locked --all-targets`. See [validation](tests/README.md) for the optional independent MF4 checks. Build this repository's manual with `mdbook build docs`.

## License and contributions

CyderVis is available under the [Apache License 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache 2.0 license, shall be dual licensed as above, without any additional terms or conditions.
