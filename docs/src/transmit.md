# Transmit messages

> **Before you send**
> Confirm the target adapter, identifier format, payload and cycle. Use a virtual interface or an authorised isolated bench. **Pause view** does not stop a send.

## Transmitting frames

To practise without a connection, [prepare two drafts of the same message](guided-examples.md#prepare-a-message-offline) and compare the bytes with a simulated frame.

1. Open the **Transmit** tab.
2. Press **+ Add new** to create a new message.
3. Enter **Cycle (ms)** from `0` to `9999`. Use `0` for a single send. A positive cycle repeats at the selected interval.
4. Select **EXT** for an extended ID. Enter **CAN ID (hex)** and up to eight bytes of **Data (hex)**. For FD, use the [CAN FD panel](can-fd.md) instead.
5. Connect to the intended interface. In [two-bus mode](interfaces.md#following-a-gateway-across-two-can-buses), select the bus for TX. Verify the row, then click **Send**.

> **Sending behaviour**
>
> 1. A **Cycle** of `0` designates a *one-shot* message — it sends once each time you click the **Send** checkbox.
> 2. Messages cannot be edited while sending. Uncheck **Send** to stop a cyclic row.
> 3. Disconnecting, stopping the interface or losing the connection disarms every row. The settings remain editable. Even if the next adapter uses the same interface name, check the target and click **Send** on each row you want to rearm.

The tab bar shows how many cyclic rows are active. Click **Stop All TX** from any tab to disarm all rows and discard queued sends, including pending one-shots. During **Stopping TX…** CyderVis blocks new sends while a write already in progress finishes. When the count returns to **0 cyclic**, you can deliberately send again. Receive, plots and recording continue throughout.

This application TX lock only affects CyderVis. It cannot recall a frame already handed to the adapter, stop another client or put the CAN controller into [listen-only mode](https://canlogger.csselectronics.com/canmod-intro/install/secondary-can-troubleshooting/). The controller may still acknowledge bus traffic. Configure silent mode on the controller if your setup requires passive monitoring.

Use **Enter** and **Shift+Enter** to move down and up through editable fields in the same column. **Float32 calculator** converts a number into little-endian or big-endian bytes and copies the result as hex.

## Transmit messages from the DBC

Load the same DBC used for decoding on the DBC tab, then select **Add DBC
message** on the Transmit tab. Choose a message to populate its ID, frame format
and named signal fields. Messages start with sending disabled. Enter physical
values for floats and scaled signals; unscaled unsigned fields accept decimal
integers or `0x`-prefixed hex. Bounds, bit widths and scaling are checked before
transmission. **+ Add new** remains available for raw hex frames.

DBC float32/float64 signals must declare `SIG_VALTYPE_` (1 for float32, 2 for
float64). Extended IDs in DBC files include bit 31: ID `0x10302` is written as
`2147549954`. For example:

```text
BO_ 2147549954 SetComplementaryFilter: 8 PC
 SG_ alpha : 0|32@1+ (1,0) [0.001|0.1] "" Device
 SG_ odr : 32|8@1+ (1,0) [0|11] "" Device
 SG_ output_type : 40|8@1+ (1,0) [0|1] "" Device
SIG_VALTYPE_ 2147549954 alpha : 1.
```

Replacing or clearing the DBC disables existing DBC transmit rows. Add them again
to use the new definitions. Multiplexed, overlapping or longer-than-eight-byte definitions
show a reason they cannot be selected. DBC rows always send classic CAN.
Use the FD one-shot panel for FD frames, including short FD payloads.
Ranges with equal minimum and maximum are treated as unspecified.
