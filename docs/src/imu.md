# Inspect a Cyder IMU

## Inspecting a Cyder IMU

For a read-only introduction, start with the [simulated exchange](https://github.com/cyborg-dynamics-engineering/cyder-vis/tree/main/examples) in the [offline viewer](viewer.md). The built-in dashboard example illustrates motion data. This chapter covers a separate device inspection project.

Open `examples/imu.cydervis` beside the original `examples/imu.dbc`. The **IMU** tab is specific to that profile and device 02. Opening stays offline. The example baseline is synthetic. Check the target and connect the intended local interface on an isolated bench. Use a single requester. The panel collects identity, version fields, periodic status and configuration before display filtering. These are the last values seen, including any late traffic. Compare **Expected** and **Last observed**. Choose **Use observed values as baseline** and save a separate project to retain the comparison.

For each read, stop cyclic transmission, inspect the interface name, select **Arm one read** and click one request. The profile sends only an extended zero-byte GetProductInfo (`000FFF02`) or GetConfig (`00040802`). It has no configuration, flash, calibration, reset or reboot action. A changed database disables the profile. Other devices and unverified mappings require separate evidence.

The Cyder IMU CAN messages specification describes GetProductInfo and ProductInfo, GetConfig and the configuration response set, Ack and Nack. The provided DBC defines the payload layouts. A product read requires ProductInfo. A configuration read requires all ten replies with message numbers 401–406 and 411–414 in hexadecimal and device suffix 02. Status is unsolicited. A matching Ack identifies the command but cannot complete a read alone. A Nack carries a status byte without a request identifier, so attribution requires one requester. CyderVis uses a one-second local deadline after transport acceptance. Missing replies, wrong acknowledgements, malformed responses and device rejections are reported separately. Stop All TX or disconnect cancels a pending read. After an uncertain result, check for late traffic and reconnect before retrying.

Open `examples/imu-simulator.log` in the file viewer with the example DBC for a simulated exchange. GyroFilter.odr_div is 5 against an expected 4. Verify physical response ordering, firmware field offsets and timing against a known device before relying on the results. Firmware builds may publish a different configuration set.
