"""Check every completed virtual-bus segment and every protected window."""
from pathlib import Path
import json
import sys
import can

base = Path(sys.argv[1]) / "out"
for marker in (base / "cydervis-continuous").glob("*/.complete"):
    path = next(marker.parent.glob("*.mf4"))
    summary = next(marker.parent.glob("*.jsonl"))
    frames = list(can.MF4Reader(path))
    assert len(frames) == json.loads(summary.read_text().splitlines()[-1])["written"]
    assert all(m.arbitration_id == 0x90002 and m.is_extended_id for m in frames)
for clip in (base / "cydervis-protected").glob("*.mf4"):
    info = json.loads(clip.with_suffix(".trigger.json").read_text())
    frames = list(can.MF4Reader(clip))
    assert len(frames) == info["frames"] == 6
    assert info["complete"] and not info["short_post"]
    assert [m.arbitration_id for m in frames] == [0x90002, 0x100] * 3
    assert [m.data[0] for m in frames[::2]] == [0, 1, 0]
