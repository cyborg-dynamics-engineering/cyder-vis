"""Check wire length, raw DLC, IDE, EDL, BRS, ESI and decoded samples independently."""
import sys
import can
from asammdf import MDF

for path in sys.argv[1:3]:
    frames = list(can.MF4Reader(path))
    assert [m.arbitration_id for m in frames] == [291] * 4
    assert [m.is_extended_id for m in frames] == [False, False, True, False]
    assert [m.is_fd for m in frames] == [False, True, True, True]
    assert [m.bitrate_switch for m in frames] == [False, False, True, True]
    assert [m.error_state_indicator for m in frames] == [False, False, True, False]
    assert [bytes(m.data) for m in frames] == [bytes([9, 8]), bytes([1, 2]), bytes(range(12)), bytes(range(64))]
    with MDF(path) as mdf:
        assert list(mdf.get("CAN_DataFrame.DLC", group=1).samples) == [2, 9, 15]
        assert list(mdf.get("CAN_DataFrame.DataLength", group=1).samples) == [2, 12, 64]
        assert set(mdf.get("CAN_DataFrame.CyderDataBitrate", group=1).samples) == {2000000}
with MDF(sys.argv[3]) as mdf:
    assert list(mdf.get("Long.End").samples) == [8095.0]
    assert list(mdf.get("Long.Motor").samples) == [2057.0]
    assert list(mdf.get("Medium.End").samples) == [2826.0]
