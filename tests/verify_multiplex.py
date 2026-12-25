"""Cross-check branch names, values and sample times with independent readers."""
import csv
import sys
from collections import defaultdict

import can
import cantools
from asammdf import MDF

raw, decoded, csv_file = sys.argv[1:]
db = cantools.database.load_file("tests/multiplex.dbc")
frames = list(can.MF4Reader(raw))
assert len(frames) == 6
assert [bytes(f.data[:2]) for f in frames[:2]] == [b"\x00\x2a", b"\x01\x63"]
expected = defaultdict(list)
for index, frame in enumerate(frames):
    try:
        signals = db.decode_message(frame.arbitration_id, frame.data)
        assert index < 4
    except cantools.database.DecodeError:
        # CyderVis keeps selector and common values for an unassigned mode.
        assert index in (4, 5)
        signals = {"Mode": 9, "Common": 11} if index == 4 else {}
    for signal, value in signals.items():
        expected[f"Mux.{signal}"].append((index * 10_000, value))

actual = defaultdict(list)
with MDF(decoded) as mdf:
    for signal in mdf.iter_channels():
        for stamp, value in zip(signal.timestamps, signal.samples, strict=True):
            actual[signal.name].append((round(stamp * 1e6), value))
assert {k: sorted(v) for k, v in actual.items()} == expected, actual

rows = defaultdict(list)
with open(csv_file, encoding="utf-8", newline="") as stream:
    for row in csv.DictReader(stream):
        if row["Name"].startswith("Mux."):
            rows[row["Name"]].append((round(float(row["Time"]) * 1e6), float(row["Value"])))
assert rows == expected, rows
