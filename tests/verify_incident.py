"""Verify every raw frame of the triggered capture with independent readers."""
import sys
from pathlib import Path

import can
from asammdf import MDF

path = Path(sys.argv[1])
with MDF(path) as file:
    assert file.start_time.timestamp() == 1_700_000_000
rows = list(can.MF4Reader(path))
expected = [(n, identifier) for n in range(102, 1602)
            for identifier in (0x123, 0x456)
            if identifier != 0x123 or not 1100 <= n < 1120]
assert len(rows) == len(expected)
for row, (n, identifier) in zip(rows, expected):
    assert abs(row.timestamp - (1_700_000_000 + n / 100)) < 1e-6
    assert row.arbitration_id == identifier
    assert bytes(row.data) == n.to_bytes(4, "little")
