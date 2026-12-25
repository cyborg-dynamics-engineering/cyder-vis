# CyderVis examples

All traffic here is synthetic. For a self-contained tour, choose **Try IMU example → Open** in the desktop app, or run `cydervis --demo`. You should see 10° pitch and 20° roll. Switch to **Trace** for the frames behind the charts.

## Files

Keep each project in the same directory as [imu.dbc](imu.dbc). Opening a project leaves transmission disarmed and does not start an interface.

| File | Try it |
| --- | --- |
| [imu-dashboard.cydervis](imu-dashboard.cydervis) | Open the editable layout in **Dashboard**. The project alone has no measurements. Use the built-in example to see a populated snapshot, or feed the [virtual bus exercise](../docs/src/index.md#try-the-dashboard-on-linux). |
| [imu.cydervis](imu.cydervis) | Inspect a device 02 profile and synthetic baseline in **IMU**. See the [read-only inspection procedure](../docs/src/imu.md) before working with hardware. |
| [imu.dbc](imu.dbc) | Decode the log below in the MF4 viewer or inspect the message and signal definitions in the DBC editor. |
| [imu-simulator.log](imu-simulator.log) | Open with **MF4 viewer → Open log…**. The 15 events include product identification and configuration traffic. `GyroFilter.odr_div` is 5, one above the baseline. |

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
