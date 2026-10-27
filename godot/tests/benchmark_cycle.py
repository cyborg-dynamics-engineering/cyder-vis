"""Measure Windows cyclic TX through the real transmit table and a virtual service.

Uses an independent observer's service event timestamps, not UI refresh timing.
Requires a win-can-utils canserver build; uses only the Python standard library.
"""
import argparse
import json
import os
from pathlib import Path
import statistics
import struct
import subprocess
import tempfile
import threading
import time


def process_cpu_seconds(process):
    """Read aggregate child CPU time without including the observer or server."""
    import ctypes
    from ctypes import wintypes
    values = [wintypes.FILETIME() for _ in range(4)]
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.GetProcessTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4
    kernel32.GetProcessTimes.restype = wintypes.BOOL
    if not kernel32.GetProcessTimes(wintypes.HANDLE(int(process._handle)), *(ctypes.byref(value) for value in values)):
        raise ctypes.WinError(ctypes.get_last_error())
    return sum((value.dwHighDateTime << 32) | value.dwLowDateTime for value in values[2:]) / 1e7


def read_exact(pipe, size):
    result = bytearray()
    while len(result) < size:
        chunk = pipe.read(size - len(result))
        if not chunk:
            raise EOFError("Service disconnected")
        result.extend(chunk)
    return result


def read_message(pipe):
    size, = struct.unpack("<I", read_exact(pipe, 4))
    if not 0 < size <= 65536:
        raise ValueError("Invalid service message length")
    return json.loads(read_exact(pipe, size))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--godot", default=os.environ.get("GODOT_BIN", "godot"))
    parser.add_argument("--canserver", required=True)
    parser.add_argument("--project", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--seconds", type=float, default=2.0)
    parser.add_argument("--periods", type=int, nargs="+", default=[1, 5, 10, 20])
    parser.add_argument("--max-fps", type=int, default=60,
                        help="Limit headless UI work to represent a normal display (default: 60)")
    args = parser.parse_args()
    if args.seconds <= 0 or args.max_fps < 1 or any(not 1 <= period <= 9999 for period in args.periods):
        parser.error("Use positive seconds/FPS and periods between 1 and 9999 ms")
    project = args.project.resolve()
    name = "cycle_bench_" + str(os.getpid())
    frames = {}
    observer_errors = []
    with tempfile.TemporaryDirectory(prefix="cydervis-cycle-") as directory:
        env = dict(os.environ, APPDATA=directory, LOCALAPPDATA=directory,
                   CYDERVIS_BENCH_INTERFACE=name,
                   CYDERVIS_BENCH_SECONDS=str(args.seconds),
                   CYDERVIS_BENCH_PERIODS=json.dumps(args.periods))
        with Path(directory, "server.log").open("w") as log:
            server = subprocess.Popen([
                args.canserver, "virtual", "--name", name, "--config",
                str(Path(directory, "interface.json")), "--bitrate", "1000000",
            ], env=env, stdout=log, stderr=log, creationflags=subprocess.CREATE_NO_WINDOW)
            pipe = None
            observer = None
            try:
                deadline = time.monotonic() + 5
                while True:
                    try:
                        pipe = open(r"\\.\pipe\wincan_" + name + "_v1", "r+b", buffering=0)
                        break
                    except OSError:
                        if time.monotonic() >= deadline:
                            raise
                        time.sleep(0.02)
                hello = json.dumps(dict(version=1, id=1, op="hello",
                                        subscription={"receive": True})).encode()
                packet = memoryview(struct.pack("<I", len(hello)) + hello)
                while packet:
                    written = pipe.write(packet)
                    if not written:
                        raise EOFError("Service disconnected")
                    packet = packet[written:]
                reply = read_message(pipe)
                assert reply["kind"] == "reply" and "client_id" in reply["reply"], reply

                def receive():
                    try:
                        while True:
                            message = read_message(pipe)
                            if message["kind"] == "frame":
                                event = message["event"]
                                assert event["frame"]["data"] == [1, 2, 3], event
                                frames.setdefault(event["frame"]["id"], []).append(event["timestamp_us"])
                    except (OSError, EOFError):
                        pass  # The runner stops its own service to unblock this reader.
                    except Exception as error:
                        observer_errors.append(error)

                observer = threading.Thread(target=receive, daemon=True)
                observer.start()
                started = time.perf_counter()
                process = subprocess.Popen([
                    args.godot, "--headless", "--path", str(project),
                    "--max-fps", str(args.max_fps),
                    "--script", "res://tests/benchmark_cycle.gd",
                ], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8")
                try:
                    stdout, stderr = process.communicate(timeout=20 + args.seconds * len(args.periods))
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.communicate()
                    raise
                elapsed = time.perf_counter() - started
                cpu = process_cpu_seconds(process)
                output = stdout + stderr
                assert process.returncode == 0 and "Cycle benchmark passed" in output and "SCRIPT ERROR" not in output, output
                print(f"Godot CPU={cpu:.3f}s over {elapsed:.3f}s wall ({100 * cpu / elapsed:.1f}% of one core)")
            finally:
                server.terminate()
                server.wait(timeout=5)
                if observer:
                    observer.join(timeout=5)
                    assert not observer.is_alive(), "Observer did not stop"
                if pipe:
                    pipe.close()
    assert not observer_errors, observer_errors
    for period in args.periods:
        timestamps = frames.get(0x100 + period, [])
        intervals = [(b - a) / 1000 for a, b in zip(timestamps, timestamps[1:])]
        assert intervals, f"No frames for {period} ms"
        ordered = sorted(intervals)
        print(f"requested={period}ms frames={len(timestamps)} "
              f"mean={statistics.mean(intervals):.3f}ms median={statistics.median(intervals):.3f}ms "
              f"p95={ordered[int(len(ordered)*.95)]:.3f}ms max={max(intervals):.3f}ms")
    assert len(frames.get(0x200, [])) == 2, "One-shot must send once per activation"
    resumed = frames.get(0x300, [])
    assert len(resumed) > 10, "Cyclic transmission did not resume"
    assert any(b - a > 150_000 for a, b in zip(resumed, resumed[1:])), "Transmission did not pause"
    print("One-shot and pause/resume checks passed")


if __name__ == "__main__":
    main()
