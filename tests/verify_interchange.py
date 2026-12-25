"""Check the original log and MF4 against the independent Python readers."""
from csv import DictReader
from decimal import Decimal
from pathlib import Path
import sys

import can
from asammdf import MDF

root = Path(sys.argv[1])
with (root / "log.csv").open(encoding="utf-8", newline="") as f:
    rows = list(DictReader(f))
messages = list(can.CanutilsLogReader(root / "capture.log"))
stamps = [Decimal(line.split()[0][1:-1]) for line in (root / "capture.log").read_text().splitlines()]
order = sorted(range(len(messages)), key=stamps.__getitem__)
assert len(rows) == len(messages) == 5
for i, row in zip(order, rows):
    msg = messages[i]
    assert Decimal(row["Time"]) == stamps[i]
    assert row["Interface"] == msg.channel
    assert int(row["ID"], 16) == msg.arbitration_id
    assert (row["Format"] == "extended") == msg.is_extended_id
    assert (row["RTR"] == "true") == msg.is_remote_frame
    assert (row["FD"] == "true") == msg.is_fd
    assert (row["BRS"] == "true") == msg.bitrate_switch
    assert (row["ESI"] == "true") == msg.error_state_indicator
    assert bytes.fromhex(row["Data"]) == msg.data
    assert int(row["DLC"]) == (9 if msg.is_fd else msg.dlc)
    assert int(row["Length"]) == len(msg.data)
    if row["Signal"]:
        assert row["Unit"] == "ticks"
        assert int(row["Value"]) == int.from_bytes(msg.data, "big" if msg.is_extended_id else "little", signed=msg.is_extended_id)
with (root / "groups.csv").open(encoding="utf-8", newline="") as f:
    rows = list(DictReader(f))
source = list(can.MF4Reader(next(root.glob("*-raw.mf4"))))
assert len(source) == len(rows) == 4
assert [int(r["ID"], 16) for r in rows] == [0x124, 0x123, 0x125, 0x123]
assert sorted((int(r["ID"], 16), bytes.fromhex(r["Data"])) for r in rows) == sorted(
    (m.arbitration_id, bytes(m.data)) for m in source
)
with MDF(next(root.glob("*-decoded.mf4"))) as mdf:
    assert list(map(int, mdf.get("Width.Counter").samples)) == [2**53, 2**53 + 1]
