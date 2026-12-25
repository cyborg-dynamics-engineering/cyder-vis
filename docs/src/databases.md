# Decode messages and edit a DBC

## Adjust display options

Choose **Display** or right-click any heading in the receive table to change **CAN ID**
(hexadecimal or decimal), **Data** (hexadecimal or decimal), or
**Time** (frequency in Hz or period in ms). The menu marks the current
selection and changes apply immediately. Right-click a row to clear its ID or use **Clear all** to reset the table.

## Load a `.dbc` file to decode frames

A **DBC file** defines how to decode CAN frames into human-readable signals.
You can learn more about the DBC format here:
<https://docs.openvehicles.com/en/latest/components/vehicle_dbc/docs/dbc-primer.html>

We provide example `.dbc` files for Cyder products at:
<https://github.com/cyborg-dynamics-engineering/cyder-vis/tree/main/examples>

To load a `.dbc` file:
1. Open **DBC** and click **Load DBC file…**.
2. Select your `.dbc` file.
3. When connected, choose **Validate files**, review the proposed change and select **Apply validated snapshot**. The receive table shows known messages as named signals with units.

## Using several databases

In **DBC → Manage databases…**, add files, choose a logical bus for each and select which bus the live interface represents. The assignments use bus numbers 1 and 2. **Validate files** stages up to 64 databases. Standard and extended IDs are independent. For each duplicate on a bus, review both file names, messages and signal layouts. Choose a specific source or **Raw only**. Resolve duplicates within one file in the editor. **Cancel changes** discards the draft. A failed validation leaves the current view and filters intact.

After editing an external file, choose **Stage reload** and review all conflicts again. Applying a change waits for Stop All TX, invalidates DBC transmit rows, resets decoded plots and refreshes timing rules. Finish and disarm incident capture first. Continuous recording and the receiver stay active. Use **Record all** for uninterrupted raw coverage. A capture summary records the old and new map fingerprints and the counts already delivered and written at the switch. Numbered MF4 groups such as `[map 1]` begin at the corresponding boundary. The original groups use map 0.

Save a project and keep a portable copy of the DBCs for each revision. Projects include bus assignments, resolutions and normalized file fingerprints. A mismatch opens a draft for relinking and review with sending disabled. To examine a raw group offline, restore the matching project and choose **Use current map in file viewer**. Check the fingerprint against the summary. The viewer uses that snapshot until you change it. Use the decoded capture to see all revisions together.

## Multiplexed messages

CyderVis reads a single unsigned integer selector (`M`) and chooses the matching branch (`m0`, `m1`, etc.) using its raw bits before scaling. For example, with `tests/multiplex.dbc`, an eight-byte frame on ID `0x123` starting with `00 2A` gives **Mode 0** and **A = 42**. A frame starting with `01 63` gives **Mode 1** and **B = 99**. Both include **Common**. An inactive signal contributes no plot point, CSV measurement or MF4 sample.

The receive table also shows the payload. An unknown mode keeps the selector and common signals with a warning. Short multiplexed frames, multiple or nested selectors and extended mappings (`SG_MUL_VAL_`) show a warning and raw data. Select **Non-decoded frames** to keep these raw frames when filtering. Multiplexed DBC transmission is disabled.

Decoded MF4 uses a separate channel group for each branch. In **Raw + decoded**, open the raw file with the same DBC to see the branches in arrival order. **Decoded signals** alone keeps multiplexed payloads in an additional CAN group or raw CSV rows. Clear the viewer DBC to inspect the bytes without decoding.

## Creating and editing DBC files

The **DBC** tab contains **Load DBC file…** for live CAN decoding, a display of
the loaded path, and **Clear DBC**. Connected changes require validation and review. **Filter…** selects decoded message types from the loaded database,
with **Select all**, **Deselect all**, and **Non-Decoded Frames** controls matching
the MF4 viewer. This selection applies to live received data and trace. It also
limits future recordings when **Follow filters** is selected.
The DBC selection can be changed while connected and is retained on reconnecting
to the same DBC. A reload keeps selected names that remain available. Clearing all definitions resets the selection.

Open **DBC → Open DBC tool…** to create a database or open an existing
`.dbc` file. The tool works without connecting to a CAN interface.

In **Decoded editor**, select **Database / Nodes** to edit the version and node
list. **+ Message** creates a CAN message. Select it to edit its name, decimal
or hexadecimal CAN ID, standard/extended format, payload length and transmitter.
Use **+ Signal** to add a signal, then edit its bit layout, byte order, signed
or floating-point type, factor, offset, range, units, receivers and multiplexing.
Physical values use `raw × factor + offset`. Comments and value labels are also
editable. Change the raw integer and meaning directly in the value-label cells.
**Apply changes** validates the form and updates the DBC definition. **Revert form** restores the last applied values.

Switch to **Raw DBC** to edit the source directly. Switching back parses it into
the readable forms. Invalid source remains in the raw editor until corrected.
Additional attributes, global value tables and other ancillary statements are
preserved during form edits; references follow changed message IDs and signal
names. Deleting a definition removes metadata referencing that definition.

**Validate** checks the database. **Save** and **Save as…** write a `.dbc` file
using the native file picker when a destination is needed. UTF-8 and Windows-1252
files can be opened; saves use UTF-8. New, Open and closing the tool prompt before
discarding unsaved edits. To use the edited file for live decoding or MF4 viewing,
save it and load it through the corresponding DBC picker.
