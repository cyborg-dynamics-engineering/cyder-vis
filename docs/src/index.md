# CyderVis

Build a dashboard from CAN signals, inspect the frames behind a measurement and record a test run on Windows or Linux. You can edit a dashboard, inspect a saved capture and work on a DBC file without a CAN adapter.

[Windows setup](getting_started_windows.md) · [Linux setup](getting_started_linux.md) · [User guide](cydervis_user_guide.md)

![motion dashboard showing simulated pitch, roll, angular velocity and acceleration](images/cydervis_dashboard.png)

## Open your first dashboard

1. Start CyderVis and choose **Try dashboard example → Open**. From a terminal you can also use `cydervis --demo`. The **Simulated · Offline** label means you are looking at a fixed 12-second snapshot. Nothing is sent to a CAN bus.
2. Read the gauges at the end of the snapshot. Pitch is **10°** and roll is **20°**, so **Positive roll** is on.
3. Choose **Edit** on **Attitude & angular velocity**. Pitch and roll share the top row. The three gyro signals use a different scale below. Change **Time span** to 5 seconds and select **Done**. Only this chart changes.
4. Right-click **Receive** and choose **Split below**. Look for extended ID `00080302` (**TiltAngles**). Open **Trace** to see the individual frames. [Inspect history](dashboard.md#inspect-history) explains how to jump from a chart to a frame.
5. Drag the divider to give the charts more room, or choose **Merge tabs** to return to one pane. Use **Main menu → Save project as…** to keep your layout. [Export a portable copy](workspace.md#sharing-a-bench-project) to take it and the DBC to another machine.

A project stores display settings and database references. Opening [imu-dashboard.cydervis](https://github.com/cyborg-dynamics-engineering/cyder-vis/tree/main/examples) beside `imu.dbc` restores the layout with empty charts. Choose **Try dashboard example** again to reload the simulated measurements.

## Try the dashboard on Linux

Install the [Linux CAN tools](getting_started_linux.md#connect-to-socketcan). With the example project open, choose **Interface → Add interface… → Create virtual CAN**. Select **Start** and then **Connect** on the new virtual interface. Return to **Dashboard**.

The commands below use `vcan0`. Check the name of the virtual interface you just created and substitute it if needed. Use only that virtual interface for this exercise.

```sh
cansend vcan0 00080302#00002041000070C1
```

The **Pitch** gauge should read 10° and **Roll** should read −15°. **Positive roll** should be off. Now send another sample.

```sh
cansend vcan0 00080302#0000A0C00000A041
```

Pitch changes to −5°, roll changes to 20° and the indicator turns on. Both frames use the extended **TiltAngles** ID. Only the widgets connected to these two signals receive new data.

When finished, choose **Disconnect** and then **Stop** on the virtual interface you created.

## Explore further

- [Add and arrange dashboard widgets](dashboard.md#dashboard) or [find a frame from a chart](dashboard.md#inspect-history).
- [Inspect a simulated log](viewer.md#viewing-a-saved-mf4-capture-or-candump-log) or [replay a recording](viewer.md#replaying-a-recording) offline.
- [Record a fault window](record.md#triggered-recording) or [compare two firmware runs](cli.md#comparing-firmware-runs).

## Cyder CAN devices

[Explore the Cyder product range](https://www.cyborgdynamicseng.com/cyder-store)

[<img src="images/cyder_store.png" alt="Cyder Store" width="700">](https://www.cyborgdynamicseng.com/cyder-store)
