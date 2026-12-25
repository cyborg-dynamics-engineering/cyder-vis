"""Cross-check inclusive A–B selection, samples and epoch."""
import sys
import can
import numpy as np
from asammdf import MDF

path, stored = sys.argv[1:]
with MDF(path) as file:
    assert file.start_time.timestamp() == 1_700_000_000
    if stored == "1":
        signal = file.get("Power.Voltage")
        assert signal.unit == "V"
        np.testing.assert_allclose(signal.samples, [48, 49.1, 48, 48.05])
        np.testing.assert_allclose(signal.timestamps, [.024, .036, .048, .108])
    else:
        frames = list(can.MF4Reader(path))
        assert [int.from_bytes(f.data[:2], "little") for f in frames] == [48000, 49100, 48000, 48050]
        assert [round((f.timestamp - 1_700_000_000)*1000) for f in frames] == [24, 36, 48, 108]
