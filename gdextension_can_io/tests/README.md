# Validation

Build the extension before running the Godot integration tests. The existing
godot-rust 0.4 binding supports Rust 1.88, which is also used in CI:

```text
cargo +1.88 test --manifest-path gdextension_can_io/Cargo.toml --locked --lib
cargo +1.88 build --manifest-path gdextension_can_io/Cargo.toml --locked
python godot/tests/run_tests.py /path/to/godot
```

MF4 writing is compiled into the extension and all native writer tests run
without Python. For independent read-back validation, install the optional test
tools and set `CYDERVIS_MF4_VERIFY_PYTHON` to that Python interpreter before
running Cargo tests:

```text
python -m pip install "python-can[mf4]>=4.6,<5" "asammdf>=8,<9"
```

The verifier reopens 6,013 recorded frames with python-can and asammdf, checking
raw data, flags, multiple interfaces, filtering, timestamps, units and decoded
channels across chunk boundaries. Only this independent verification step is
skipped without the environment variable. Python is never needed for recording.

The same interpreter generates independent reader fixtures with uncompressed,
deflate and transposed-deflate data. Native reader tests check paging, DBC
decoding, big-endian signed values, linear conversions, units, invalid samples
and exact 64-bit integers. Malformed links, truncated blocks and cancellation
are also tested without Python. Godot viewer tests use the compressed fixtures
in `godot/tests/mf4`; regenerate their contents with
`python gdextension_can_io/tests/make_mf4_fixtures.py /temporary/output` (the
viewer fixtures are `raw-2.mf4`, `signals-2.mf4` and `empty.mf4`, renamed to
`raw.mf4`, `signals.mf4` and `empty.mf4`). Opening files needs no Python runtime.

The Godot runner checks script errors and completion markers as well as exit
codes. Interface command planning is tested without changing the host's network
configuration; physical adapter operations still need Windows/Linux hardware
validation.

External-interface tests check that Add interface greys running/busy adapters
without saved names, including gsusb serial and USB-location aliases, normalized
COM/PCAN selectors, `auto` selection, multiple USB channels and up/down changes.
Opening the popup or changing service state refreshes availability; bus-loading
updates alone do not trigger another hardware probe.

Timestamp tests inject hardware ticks with deliberately different host/delivery
times and verify unchanged hardware spacing, zero/missing timestamps, reordered
samples, extended counter rollover and clock resets. A mock service exercises
the timestamp fields over the actual named-pipe protocol. Trace controls offer
system UNIX epoch, app time (default), and restart on recording. The selected
origin applies to trace, CSV and MF4, while hardware intervals remain unchanged.
Origin controls lock during recording. A failed start does not reset time; older
or queued samples may appear negative after restarting a recording origin.
MF4 headers identify the selected origin, keeping absolute UTC time consistent.
Native and optional independent readers check all three origins, raw/decoded
agreement, and recordings started an hour after app launch.

The Windows hardware indicator requires a gsusb/PCAN adapter with an explicitly
reported hardware timestamp capability. gsusb uses the firmware HW_TIMESTAMP
feature bit, not the model name. Unknown/unsupported adapters, SLCAN and virtual
interfaces have no indicator. Supported adapters show disabled, waiting for
hardware ticks, enabled, or host fallback according to service configuration and
received frames. Disconnect clears the indicator. The mock service checks these
states and all time origins through Godot on the actual named-pipe protocol.
The current Linux crosscan receive API does not expose hardware timestamp
metadata, so it does not advertise hardware timestamping in this UI.

## Cyclic transmit timing (Windows)

After building the extension, run the actual Godot transmit table against a
separate virtual win-can-utils service and observe it with an independent client:

```powershell
python godot/tests/benchmark_cycle.py --godot 'C:/path/to/godot.exe' --canserver 'C:/path/to/canserver.exe'
```

This starts and stops its own virtual service, uses temporary configuration, and
checks one-shot and pause/reconnect behavior. Intervals come from the observer's
service frame timestamps; UI refresh rate is not the measurement clock. Physical
adapter, driver and bus timing still require a two-adapter test.

Before the event-driven worker, the 100 ms receive timeout delayed outgoing
frames and released them in bursts. Godot's physics loop also limited cyclic
scheduling to approximately 60 Hz. In a local Windows debug build with Godot
4.7.1, the old implementation produced 100–111 ms gaps even with 1–10 ms cycles.
The worker now wakes on commands and schedules cyclic frames using monotonic
deadlines, preserving cadence and skipping missed slots. Validation and DBC
encoding happen once when enabling a row. No transmit queue lock spans device I/O.

Initial event-driven results using Tokio's coarse timer (2 seconds per requested
period, virtual 1 Mbps bus):

| Requested cycle | Mean interval | 95th percentile | Maximum |
| --- | --- | --- | --- |
| 1 ms | 1.420 ms | 2.093 ms | 3.121 ms |
| 5 ms | 4.999 ms | 6.081 ms | 7.101 ms |
| 10 ms | 10.001 ms | 11.072 ms | 12.036 ms |
| 20 ms | 19.991 ms | 21.380 ms | 37.608 ms |

### Native high-resolution deadlines

Tokio's timer wheel has millisecond granularity. A requested 1 ms cycle can wake
late enough to skip its next slot. The worker now uses a cancellable native timer:

- Windows: a high-resolution waitable timer and one sleeping helper thread per
  connected bus. Dropping a wait interrupts it; dropping the timer joins its
  helper and closes both handles. No process priority or system timer-resolution
  changes are required. See Microsoft's [waitable timer documentation](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createwaitabletimerexw).
- Linux: a nonblocking `CLOCK_MONOTONIC` timerfd registered with Tokio's I/O
  reactor. Dropping a wait disarms it, and rearming cannot consume a cancelled
  deadline. There is no helper thread on Linux. See the [timerfd manual](https://man7.org/linux/man-pages/man2/timerfd_create.2.html).

Both paths sleep between deadlines and fall back to Tokio if native timer
creation or operation fails. Scheduler unit tests keep Tokio's virtual clock;
separate real-clock native tests check cancellation, rearming and early expiry.
The CAN runtime uses two workers to reduce wakeup migration on large machines.

For a longer 1 ms transmit test (the runner reports child CPU time as well):

```powershell
python godot/tests/benchmark_cycle.py --godot 'C:/path/to/godot.exe' --canserver 'C:/path/to/canserver.exe' --seconds 10 --periods 1
```

Ten-second Windows debug-build samples averaged 1.006–1.026 ms with 95th
percentiles of 1.103–1.424 ms. Occasional 18–23 ms outliers remain. The final
main-project run averaged 1.017 ms (p95 1.424 ms, maximum 18.436 ms). One run with
two runtime workers averaged 1.026 ms and used 31.9% of one CPU core for the whole
headless Godot process. A control using the same two workers and the coarse timer
averaged 2.347 ms and used 11.7% of one core; it sent fewer than half as many
frames. Whole-process CPU use varied from 31.9% to 44.9% of one core across
native-timer runs. The runner caps UI work at 60 FPS independently of CAN scheduling.

The Linux native timer module was cross-compiled and executed under WSL:
cancellation/rearming tests passed, and 5,000 deadlines at 1 ms averaged 1.000 ms
(p95 1.098 ms, maximum 1.207 ms). This is a timer-only measurement, not a Linux
SocketCAN end-to-end or physical-adapter result.

These are observations, not real-time guarantees. OS timer resolution, process
scheduling, service acknowledgements, recording and adapter latency still cause
jitter. The worker serializes each acknowledged write with receive processing;
sustained adapter throughput does not guarantee equally precise cyclic timing.
