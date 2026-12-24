"""Independent decoding of the generated DBC against the original frames."""
import sys

import can
import cantools

db = cantools.database.load_file(sys.argv[1])
values = []
for frame in can.CanutilsLogReader(sys.argv[2]):
    msg = next(m for m in db.messages if m.frame_id == frame.arbitration_id
               and m.is_extended_frame == frame.is_extended_id)
    values.extend(msg.decode(frame.data).values())
assert values == [-684.0, 135.5, -684.0]
