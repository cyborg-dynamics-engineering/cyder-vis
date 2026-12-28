# CyderVis

Build a dashboard from CAN signals, inspect the frames behind a measurement and record a test run on Windows, macOS or Linux. You can edit a dashboard, inspect a saved capture and work on a DBC file without a CAN adapter.

[**Open web app**](https://app.cydervis.com/) · [Windows setup](getting_started_windows.md) · [macOS setup](getting_started_macos.md) · [Linux setup](getting_started_linux.md) · [Tabs and controls](tabs.md) · [Guided examples](guided-examples.md) · [Find a task](cydervis_user_guide.md)

[![Motion dashboard showing demonstration pitch, roll, angular velocity and acceleration](images/cydervis_dashboard.png)](images/cydervis_dashboard.png)

## Open your first dashboard

1. Start CyderVis and choose **Try dashboard example → Open** on **Interface** or in the three-line **Main menu**. From a terminal you can also use `cydervis --demo`. The [web demo](https://app.cydervis.com/?demo) opens the same vehicle demonstration. Nothing is sent to a CAN bus.
2. Switch on **Pump** and check the current. Turn off **Drive** to see GPS speed and motor RPM fall to zero. Use **Pause view** to inspect a sample. The dashboard menu offers **Vehicle**, **Power & GPS** and **Motion**.
3. Select **Motion** and choose **Edit** on **Attitude & angular velocity**. Pitch and roll share the top row. The three gyro signals use a different scale below. Change **Time span** to 5 seconds and select **Done**. Only this chart changes.
4. Right-click **Receive** and choose **Split below**. Find **TiltAngles** at extended ID `00080302`. Its two values match the gauges. Open **Trace** to see the individual frames.
5. Drag the divider to give the charts more room, or choose **Merge tabs** to return to one pane. Use **Main menu → Save project as…** to keep your layout. [Export a portable copy](workspace.md#sharing-a-bench-project) to take it and the DBC to another machine.
6. Choose **Interface → Stop demonstration** to clear the demonstration readings. **Pause view** keeps the demonstration loaded and the connection controls disabled.

A project stores display settings and database references. Opening [imu-dashboard.cydervis](https://github.com/cyborg-dynamics-engineering/cyder-vis/tree/main/examples) beside `imu.dbc` restores the layout with empty charts. Choose **Try dashboard example** again to reload the demonstration data.

**Next, try a measurement.** [Measure the time between two pitch peaks](guided-examples.md#measure-two-pitch-peaks) and jump to the frame that produced one of them. The [tab guide](tabs.md) explains where to look for a control, including the ones that need a live connection.

## Try the dashboard on Linux

Use a virtual CAN pair to feed live samples into the dashboard without an adapter. One end sends, the other receives. With a single `vcan` interface, frames from a local `cansend` can appear as **local echo** in Trace and leave the gauges empty.

Install the [Linux CAN tools](getting_started_linux.md#connect-to-socketcan). You need a kernel with `vxcan` support and permission to create network interfaces. Use two unused names. If creation fails or either name is already in use, stop here.

```sh
sudo ip link add dev cvmon type vxcan peer name cvsend &&
sudo ip link set cvmon up &&
sudo ip link set cvsend up &&
ip -details link show cvmon
```

Check for `cvmon@cvsend` and `vxcan`. Open **Main menu → Try dashboard example → Open** if the example is not already loaded. On **Interface**, choose **Stop demonstration**, then **Connect** on **cvmon**. Return to **Dashboard**. Send only to the **cvsend** end you just created.

[![Interface listing cvmon and cvsend as separate running interfaces, each with Connect and Stop](images/virtual-pair.png)](images/virtual-pair.png)

```sh
cansend cvsend 00080302#00002041000070C1
```

**Pitch** should read 10°, **Roll** should read −15° and **Positive roll** should be off. Send another sample.

```sh
cansend cvsend 00080302#0000A0C00000A041
```

Pitch changes to −5°, roll changes to 20° and the indicator turns on. Both frames use the extended **TiltAngles** ID. Only the widgets connected to these two signals receive new data.

Continue to [capture a missing heartbeat](guided-examples.md#capture-a-missing-heartbeat) with this pair, or finish here.

### Remove the virtual pair

Choose **Disconnect**. Delete only the pair you created above. Deleting one end removes both.

```sh
sudo ip link delete dev cvmon
```

## Explore further

- [Reopen a two-bus workspace](guided-examples.md#reopen-a-two-bus-workspace) with two named dashboards and independent Receive and Trace filters. The sample includes its DBC.
- [Choose what to save](workspace.md#choose-what-to-save) when moving a project or a complete workspace to another computer.
- [Add and arrange dashboard widgets](dashboard.md#dashboard) or [find a frame from a chart](dashboard.md#inspect-history).
- [Inspect a simulated log](viewer.md#viewing-a-saved-mf4-capture-or-candump-log) or [replay a recording](viewer.md#replaying-a-recording) offline.
- [Record a fault window](record.md#triggered-recording) or [compare two firmware runs](cli.md#comparing-firmware-runs).

## Cyder CAN devices

[Explore the Cyder product range](https://www.cyborgdynamicseng.com/cyder-store)

[<img src="images/cyder_store.png" alt="Cyder Store" width="700">](https://www.cyborgdynamicseng.com/cyder-store)
