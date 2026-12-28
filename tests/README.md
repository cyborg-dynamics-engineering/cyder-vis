# Validation

From the repository root, run the following commands with stable Rust and Git LFS.

```sh
git lfs pull
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --release --locked
```

For a quick test of the built executable, use [the offline dashboard example](../README.md#first-dashboard) and [record and compare synthetic traffic](../examples/README.md). Before packaging a version, check the [manual](../CONTRIBUTING.md#update-the-manual) and complete the [candidate checklist](../RELEASING.md#check-a-candidate).

The desktop tests drive egui with pointer and keyboard input without opening an OS window. They exercise the receive table, display formats, tab layout, live filters, DBC editing, MF4 paging, row copying and export dialogs. The examples also include a Rust DBC generator and a parser.

The native window tests invoke deferred viewport callbacks while the parent receives no redraws. They check independent input, worker replies, closing one of several tools and canceling a prompt with unsaved changes. The compositor and system clipboard still need a desktop check.

## Web and live CAN

Run `cargo run --locked -- web --demo` and open the full private link in a WebGL 2 browser. Follow the [Linux virtual pair exercise](../docs/src/index.md#try-the-dashboard-on-linux) from **Interface → Connect**. Check the pitch and roll gauges after each sample, then compare **Receive**, **Timing** and **Trace**. Reload while connected and verify that the dashboard labels and the frame history remain visible. Check that Transmit starts disarmed. Close the tab, wait over 30 seconds and reopen the original link to check that the bus disconnected. Follow the exercise's cleanup instructions.

For the reverse direction, watch the other adapter with an independent receiver. In **Transmit**, add a raw row with ID `321`, data `C0 FF EE 01` and cycle `0`. Enable TX, check for silence, click **Send** once and verify one matching frame. Send ID `322` with `DE AD BE EF` every 100 ms. Switch to another browser tab for over 30 seconds and verify that the cadence continues. Return and check that **Stop All TX** disarms it. Enable TX and repeat, closing the page with the cycle active. Check that writes stop after the page connection closes and that reopening requires a new explicit selection.

On an isolated pair of physical adapters, set matching bitrates and connect the receiving adapter in the web app. Use an independent sender on the other adapter. Compare the count in Trace with the sender and receiver counters for a burst smaller than the trace capacity. Check errors and drops, disconnect and restore the adapters.

## CAN FD checks

Run `cargo test --locked --lib fd_` with `CYDERVIS_MF4_VERIFY_PYTHON` set to the Python executable with python-can and asammdf installed. The test invokes `verify_fd.py` on the original capture, exported interval and decoded file. Linux also checks the SocketCAN packet layout, malformed datagrams and simulated controller settings. These tests require no adapters. Follow the [isolated two-adapter procedure](../docs/src/can-fd.md#isolated-fd-bench-check) to validate a specific controller and driver.

## Wayland window check

1. In a Wayland session, copy `0.001` from another application before opening **Transmit → Float32 calculator**.
2. With the calculator active, press **Ctrl+V** once. Check for one copy of the value and little-endian bytes `6f 12 83 3a`.
3. Cover the main CyderVis window with another application, leaving the calculator visible. Edit the value and change byte order. Verify that the output updates and that the window responds to **Escape**.
4. Open **MF4 viewer** and the DBC editor at the same time. Cover only the main window, page through a capture, edit a new DBC and cancel its discard prompt. Verify the edit remains and closing one tool leaves the others open.

## Receive table benchmark

For a repeatable receive-table workload, run `cargo test --release --locked --lib receive_table_workload -- --nocapture`. It updates 200 CAN IDs with eight bytes each and reports the median and 95th percentile across 100 frames after warm-up. The measurement includes collecting pending rows, updating egui and tessellating the UI. It excludes transport, GPU drawing and presentation.

## Independent MF4 verification

The application and its built-in tests run entirely in Rust. The optional interoperability checks use python-can and asammdf as independent implementations.

```sh
python -m pip install "python-can[mf4]>=4.6,<5" "asammdf>=8,<9" "cantools>=40,<42"
```

Set `CYDERVIS_MF4_VERIFY_PYTHON` to that interpreter's full path and run the test suite again. CI enables this on Windows, macOS and Linux. The verifier reopens 6,013 frames, checking data, flags, multiple interfaces, filtering, units, timestamps and decoded channels across chunk boundaries. It checks all three time origins. The reader tests use independently generated fixtures with uncompressed, deflate and transposed-deflate data.

The viewer fixtures in `tests/mf4` can be regenerated with `python tests/make_mf4_fixtures.py /temporary/output`. Use `raw-2.mf4`, `signals-2.mf4` and `empty.mf4`, renamed to `raw.mf4`, `signals.mf4` and `empty.mf4`.

For independent multiplex testing, set `CYDERVIS_MUX_VERIFY_PYTHON` to its interpreter path. Run `cargo test --locked --lib multiplex`. The verifier compares every active sample and timestamp in the decoded CSV and MF4 with the original raw stream read by python-can and decoded by cantools. The fixtures include alternating branches, an unknown selector, a short payload and a guarded extended mapping.

## Bench projects

Run `cargo test --locked --lib project`. The fixtures cover both path conventions and line endings, relocation, selective export, local remapping, missing and changed definitions, relinking, malformed and future versions, failed saves and disarmed templates. A mock checks that opening never connects or submits traffic.

## Live and offline timeline

Run `cargo test --locked --lib timeline`. The simulated data includes a 50 mV ripple, a 6,000 rpm signal, a spike and a dropout. Tests cover separate scales, 12 ms cursor spacing, trace navigation, play, pause, seeking and stepping with a mock CAN probe on both UI and worker threads. Raw and stored-signal slices reopen with their original epoch and selected markers. The optional Python checks independently verify the slice boundaries and values.

## Direction and timestamp provenance

Run `cargo test --locked --lib provenance` and `cargo test --locked --lib socketcan`. Windows tests use a private broker pipe with delayed hardware messages, host fallback, a counter restart, a local echo, an identical peer reply and a rejected write. The optional Python checks inspect standard direction, bus numbers, event codes, intervals and software attempts. The reader checks support python-can 4.6 and 4.7, which expose different channel numbering. Linux tests use real kernel timestamp ancillary messages on local datagrams and synthetic SocketCAN metadata. Verify driver echo behavior and counter timing separately on hardware with a second, independent observer.

## Trace history

Run `cargo test --locked --lib trace` and `cargo test --locked --lib changed_bytes`. These cover one match followed by 10,000 unrelated frames, pause while recording, wraparound, changing filters, scoped comparisons, bounded storage with many IDs and egui navigation, pinning and raw copying.

## Triggered recording

Run `cargo test --locked --lib incidents` for a 100 Hz heartbeat hidden after warm-up, a 200 ms outage, background traffic and exact 10 s before and 5 s after capture. With the Python interpreter configured above, independent readers compare all 2,980 frames, timestamps and the epoch. The suite also checks idle completion, rearming, overlap, threshold hysteresis, bus transitions, loss, bounded history and rotation, early stop and an unavailable destination. On hardware, check reported controller transitions and real adapter throughput during the pre-trigger write.

## Transport and timing

Run `cargo test --locked --lib timing` for deterministic arrivals, jitter, reordered samples, startup grace, silent deadlines, outage transitions, DBC cycle attributes and per-interface overrides. The UI regression checks that stale frequency is replaced by status. Check actual device periods on a bench before choosing production timeouts.

Run `cargo test --locked --lib recording_scope` with the independent Python reader enabled to compare every numbered input against both CSV and MF4. The test changes the DBC and trace filters after 5,000 of 10,000 frames, with the display paused across the change. **Record all** must keep 10,000 frames and **Follow filters** must keep exactly 5,000. Separate tests cover remote and error frames, disconnect and normal shutdown while paused.

Windows tests use private protocol-v1 named pipes. They exercise interface control, actual egui transmit fields, one-shot and cyclic sends, cancellation, same-name adapter replacement and explicit rearming. A service observer checks for sends after the cancellation marker. The scheduler tests also queue sends with overdue timers under a controlled clock. The mock service injects hardware ticks with different host timestamps and checks trace, MF4, CSV, frequency and capability reporting. No test needs a physical CAN interface.

```sh
cargo test --locked --lib engine::service_tests -- --nocapture
```

Test builds use Tokio timers for virtual-clock tests. Observed service timings are diagnostic. Release builds use native deadlines. OS scheduling, service acknowledgements and adapter latency can all affect jitter.

## Desktop and hardware checks

Run the Windows-specific tests on native Windows before distribution. Wine can exercise the CLI, but its named-pipe enumeration and file-copy behaviour differ from Windows. Check discovery of an already running service and the size of the previous executable after an in-place update on Windows.

The active-receiver tests use mock service health replies, known queue-counter changes, a failing writer and a numbered stream that exceeds the plot buffer. They check loss accounting, a bus-off controller on an up service, error masks and payloads, interruption and reconnect. The Linux tests validate SocketCAN packet parsing. On a dedicated bench compare displayed error state, counters and captured error bytes with the adapter's diagnostics and a second receiver. Verify driver support before interpreting an absent error event.

1. Run `cargo run --release --locked -- --demo`. Choose **Split below** on **Receive**, inspect the table, resize the divider and verify the tabs at minimum window size.
2. Open `tests/mf4/raw.mf4` with **MF4 viewer** and load `tests/transmit.dbc`. Check paging, message filtering and CSV export. Check that a cancelled export preserves the destination.
3. In **DBC**, open the editor, modify a signal, validate, save to a new file and reopen it. Check that closing with unsaved edits prompts first.
4. On a virtual or isolated test bus, connect and verify receive, trace and recording. Check one-shot, cyclic cancellation, disconnect and reconnect with a second observer. Validate hardware timestamps with a supported adapter.
5. On Windows, verify gsusb, SLCAN and PCAN discovery and nickname persistence. On Linux, check SocketCAN and virtual CAN setup with an active polkit agent.

### Candump interchange

Run `cargo test --lib candump` with the MF4 verification environment enabled. The tests cover mixed channels, equal times, filtering, range boundaries, invalid lines and atomic conversion failure. `verify_interchange.py` checks log messages and exported rows with python-can and Python CSV, then reads the wide counters from decoded MF4 with asammdf.

### Database assignments

Run `cargo test --lib -- map_ project_database`. The tests use the example IMU and a generated battery file, conflicting definitions, per-bus choices, project relocation and a numbered stream across an acknowledged TX stop. With the independent MF4 checks enabled, `verify_map.py` compares all raw sequence numbers and the measurements on both sides of the reload. Physical CAN hardware is outside this test.

### Raw field preview

Use `cargo test --lib probe_` for a 12-bit signed and unsigned field, Intel and Motorola endpoint numbering, non-unit scaling, invalid widths, short samples, masking, bus isolation and editor cancellation. With the cantools test environment enabled, `verify_probe.py` independently decodes the generated file against the original candump log.

### Firmware comparison

Run `cargo test --lib --test compare compare_`. The viewer worker and CLI share shifted, regressed and incomplete fixtures and must produce identical JSON and evidence markers. The process test launches the compiled application, checks pass, findings, inconclusive and invalid statuses, and verifies the three-second alignment offset.

### Headless recorder

Run `cargo test --lib --test headless headless_`. A local virtual CAN feed drives the actual process without a display. The tests exercise filtering, trigger parity, quota rotation, protected storage, writer failure, drops, disconnect, forced interruption, restart and Linux SIGTERM. The Windows, macOS and Linux interoperability environments run `verify_headless.py` on completed MF4 segments and incidents. A kernel vcan or physical SocketCAN deployment is a separate check.
