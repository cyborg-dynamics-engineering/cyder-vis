# CyderVis examples

All traffic here is synthetic. [Try the vehicle demo](https://app.cydervis.com/?demo) or run `cydervis --demo` from source. Switch **Drive**, **Lights**, **Pump** and **Fan** on the dashboard. The vehicle follows an oval course. Switch off the drive to coast to a stop while the auxiliary circuits remain available.

[vehicle.cydervis](vehicle.cydervis) and [vehicle.dbc](vehicle.dbc) contain the layout and definitions for eight CAN IDs. The built-in demo generates motor and IMU frames at 50 Hz and battery, switched load and GPS frames at 10 Hz. The **Power & GPS** and **Motion** sheets show more signals. Loading the project from disk does not start the demonstration or transmit anything. For the stationary IMU exercise choose **Interface → Open snapshot**.

Follow the [guided examples](../docs/src/guided-examples.md) to match a gauge to a frame, measure the time between pitch peaks and prepare a message offline. The [tab guide](../docs/src/tabs.md) shows the controls in each view.

## Files

Keep the dashboard project in the same directory as [imu.dbc](imu.dbc). Opening a project leaves transmission disarmed and does not start an interface.

| File | Try it |
| --- | --- |
| [imu-dashboard.cydervis](imu-dashboard.cydervis) | Open the editable layout in **Dashboard**. The project alone has no measurements. Use the built-in example to see a populated snapshot, or feed the [virtual bus exercise](../docs/src/index.md#try-the-dashboard-on-linux). |
| [imu.dbc](imu.dbc) | Decode the log below in the MF4 viewer or inspect the message and signal definitions in the DBC editor. |
| [imu-simulator.log](imu-simulator.log) | Open with **MF4 viewer → Open log…**. The 15 events include product identification and configuration traffic. |
| [two-bus.cyderworkspace](../docs/src/examples/two-bus.cyderworkspace) | Choose **Load workspace…** and [check both offline bus setups](../docs/src/guided-examples.md#reopen-a-two-bus-workspace). The workspace includes the DBC, two dashboard layouts and labelled filters. |

## Rehearse a recording

From the repository root after a [release build](../README.md#for-developers), run these commands in a shell. The Linux example uses an output directory named `trial`. Choose an unused directory for your first run.

```sh
./target/release/cydervis record --project examples/imu-dashboard.cydervis --interface vcan0 --check
./target/release/cydervis record --project examples/imu-dashboard.cydervis --interface vcan0 --simulate examples/imu-simulator.log --output trial
```

Here `vcan0` matches the log. The simulation needs no CAN adapter or virtual network interface. Look under `trial/cydervis-continuous/` for a finalised segment containing a raw MF4 file and its `.capture.jsonl` summary. Use **Open MF4…** in the viewer to inspect it.

## Verify a comparison

Compare the log with itself to check your command line before using two different recordings.

```sh
./target/release/cydervis compare examples/imu-simulator.log examples/imu-simulator.log --align vcan0/00090002
```

Expect a pass and a zero alignment offset. The eight-digit ID selects an extended frame. See [comparison options and exit codes](../docs/src/cli.md#comparing-firmware-runs) for real runs.

## Rust examples

[gen_dbc.rs](gen_dbc.rs) and [print_dbc_file.rs](print_dbc_file.rs) illustrate database generation and parsing. Inspect their input and output paths before running them.
