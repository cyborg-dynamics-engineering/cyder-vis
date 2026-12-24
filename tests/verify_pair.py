"""Check the two independent bus sequences with python-can."""
import sys
import can

frames = list(can.MF4Reader(sys.argv[1]))
assert len(frames) == 8
by_bus = {}
for frame in frames:
    assert frame.arbitration_id == 291
    by_bus.setdefault(frame.channel, []).append(frame)
assert len(by_bus) == 2
for messages in by_bus.values():
    assert [m.is_extended_id for m in messages] == [False, True, False, False]
    values = [m.data[1] for m in messages]
    assert values in ([7, 7, 7, 9], [42, 42, 42, 43])
    span = (messages[-1].timestamp - messages[0].timestamp) * 1e6
    assert abs(span - (400 if values[0] == 7 else 303)) < 1
