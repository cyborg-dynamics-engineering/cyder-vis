# CyderVis

Build a dashboard from CAN signals, inspect the frames behind a measurement and record a test run on Windows or Linux. You can edit a dashboard, inspect a saved capture and work on a DBC file without a CAN adapter.

[Windows setup](getting_started_windows.md) · [Linux setup](getting_started_linux.md) · [User guide](cydervis_user_guide.md)

![IMU dashboard showing simulated pitch, roll, angular velocity and acceleration](images/cydervis_dashboard.png)

## Open your first dashboard

1. Keep `examples/imu-dashboard.cydervis` beside `examples/imu.dbc` in the checkout. While disconnected, choose **Main menu → Open project…** and open the dashboard.
2. Find **Attitude & angular velocity**. Pitch and roll share the top row. The three gyro signals use a different vertical scale directly below. Choose **Edit**, change **Time span** to 5 seconds and select **Done**. Only this chart changes.
3. Right-click **Receive** and choose **Split below**. Drag the divider to give the charts more room, or choose **Merge tabs** to return to one pane.
4. Use **Main menu → Save project as…** and choose a new name. To share the layout and its signal definitions, see [Sharing a bench project](cydervis_user_guide.md#sharing-a-bench-project).

Opening the desktop project restores the layout. The screenshot shows simulated measurements. The gauges need incoming frames to display values.

## Try the dashboard on Linux

Install the [Linux CAN tools](getting_started_linux.md#build-and-launch). With the example project open, choose **Interface → Add interface… → Create virtual CAN**. Select **Start** and then **Connect** on the new virtual interface. Return to **Dashboard**.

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

- [Add and arrange dashboard widgets](cydervis_user_guide.md#dashboard) or [find a frame from a chart](cydervis_user_guide.md#inspect-history).
- [Inspect a simulated IMU exchange](cydervis_user_guide.md#inspecting-a-cyder-imu) or [replay a recording](cydervis_user_guide.md#replaying-a-recording) offline.
- [Record a fault window](cydervis_user_guide.md#triggered-recording) or [compare two firmware runs](cydervis_user_guide.md#comparing-firmware-runs).

## Cyder CAN devices

[Explore the Cyder product range](https://www.cyborgdynamicseng.com/cyder-store)

[<img src="images/cyder_store.png" alt="Cyder Store" width="700">](https://www.cyborgdynamicseng.com/cyder-store)
