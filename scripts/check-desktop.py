"""Exercise the actual release binary and reopen its recording without a live bus."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

import can

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples"
LOG = EXAMPLES / "imu-simulator.log"


def verify(executable):
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    notes = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8").splitlines()
    if notes.count(f"## v{version}") != 1:
        sys.exit(f"Expected one ## v{version} heading in CHANGELOG.md.")

    def run(folder, *args):
        result = subprocess.run(
            [executable, *args], cwd=folder, stdout=subprocess.PIPE,
            check=True, timeout=60,
        )
        return result.stdout.decode("utf-8").strip()

    # Exercise the packaged server even on a developer machine with an override.
    os.environ.pop("CYDERVIS_CANSERVER", None)
    with tempfile.TemporaryDirectory() as folder:
        if run(folder, "--version") != f"CyderVis {version}" or "--demo" not in run(folder, "--help"):
            sys.exit("Build version or command-line help differs from this checkout.")
        if sys.platform in ("darwin", "win32"):
            tools = (ROOT / "packaging/cyder-can-utils-versions.txt").read_text().splitlines()[-1]
            if run(folder, "canserver", "--version") != f"canserver {tools}":
                sys.exit("Incorrect bundled CAN server version.")
        report = json.loads(run(folder, "compare", LOG, LOG, "--align", "vcan0/00090002"))
        if report["result"] != "pass":
            sys.exit("The bundled IMU log failed comparison with itself.")
        run(
            folder, "record", "--interface", "vcan0", "--project",
            EXAMPLES / "imu-dashboard.cydervis", "--simulate", LOG, "--output", folder,
        )
        capture, = Path(folder).glob("cydervis-continuous/*/*.mf4")
        summary = capture.with_suffix(".capture.jsonl").read_text(encoding="utf-8")
        last = json.loads(summary.splitlines()[-1])
        expected = []
        for line in LOG.read_text(encoding="ascii").splitlines():
            identifier, data = line.split()[2].split("#")
            expected.append((int(identifier, 16), bytes.fromhex(data)))
        with can.MF4Reader(capture) as frames:
            actual = [(f.arbitration_id, bytes(f.data)) for f in frames]
        if (not expected or actual != expected or last["event"] != "finish"
                or last["delivered"] != len(expected)):
            sys.exit("The MF4 recording or its summary differs from the IMU example.")
    print(f"Verified CyderVis {version}, comparison, recording and {len(expected)} frames.")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: check-desktop.py PATH_TO_EXECUTABLE")
    verify(Path(sys.argv[1]).resolve(strict=True))
