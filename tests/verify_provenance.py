"""Software attempts stay separate from CAN events and matching replies."""
import sys

import can
from asammdf import MDF

with MDF(sys.argv[1]) as file:
    assert list(file.get("Cyder_TxAttempt.CyderEvent").samples) == [3, 3, 5]
    assert list(file.get("CAN_DataFrame.Dir").samples) == [1, 1, 0, 0, 0, 0]
    assert list(file.get("CAN_DataFrame.CyderEvent").samples) == [4, 2, 1, 1, 1, 1]
    assert list(file.get("CAN_DataFrame.CyderClock").samples) == [4, 2, 1, 1, 2, 1]
    assert list(file.get("CAN_DataFrame.CyderChange").samples)[-2:] == [2, 3]
    assert set(file.get("CAN_DataFrame.BusChannel").samples) == {1}
frames = list(can.MF4Reader(sys.argv[1]))
assert len(frames) == 6
assert [bool(f.is_rx) for f in frames] == [False, False, True, True, True, True]
assert all(f.arbitration_id == 0x123 and f.data == bytes([42]) for f in frames)
assert abs(frames[3].timestamp - frames[2].timestamp - 0.001) < 1e-6
