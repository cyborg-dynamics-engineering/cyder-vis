"""Read the two raw capture formats independently of the CyderVis reader."""
import csv
import sys
from pathlib import Path

import can


def expected(follow):
    for n in range(10_000):
        identifier = 0x456 if n % 10 == 9 else (0x124 if n % 2 else 0x123)
        if not follow or (n < 5000 and n % 2 == 0) or (n >= 5000 and n % 2):
            yield identifier, n


for i, path in enumerate(map(Path, sys.argv[1:])):
    if path.suffix == ".mf4":
        events = [(frame.arbitration_id, int.from_bytes(frame.data[4:], "little"))
                  for frame in can.MF4Reader(path)]
    else:
        with path.open(encoding="utf-8", newline="") as stream:
            events = []
            for row in csv.DictReader(stream):
                identifier, data = row["Value"].split("#")
                events.append((int(identifier, 16), int.from_bytes(bytes.fromhex(data)[4:], "little")))
    assert events == list(expected(i >= 2)), (path.name, len(events))
