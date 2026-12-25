"""Verify raw continuity and a changed scale and channel layout independently."""
import sys

import can
from asammdf import MDF

frames = list(can.MF4Reader(sys.argv[1]))
assert [int.from_bytes(m.data, "little") for m in frames] == list(range(1, 101))
with MDF(sys.argv[2]) as mdf:
    for group, factor in enumerate((0.001, 0.002)):
        signal = mdf.get("Power.Voltage", group=group)
        assert list(signal.samples) == [i * factor for i in range(group * 50 + 1, group * 50 + 51)]
