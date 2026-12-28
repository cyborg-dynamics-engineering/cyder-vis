"""Build the pinned Cyder CAN Utils helper in isolation for desktop packaging."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
REPO = "https://github.com/cyborg-dynamics-engineering/cyder-can-utils.git"
REVISION = "38e73f7432156245ce9da3e214561e4cf4f28114"  # v0.2.4
VERSION = (HERE / "cyder-can-utils-versions.txt").read_text().splitlines()[-1]


def run(*args, **kwargs):
    subprocess.run(args, check=True, **kwargs)


def build(destination):
    mac = sys.platform == "darwin"
    if not mac and sys.platform != "win32":
        sys.exit("Build canserver on macOS or Windows.")
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="cydervis-canserver-") as work:
        source = Path(work) / "source"
        repo = os.environ.get("CYDERVIS_CAN_UTILS_SOURCE", REPO)
        run("git", "init", "-q", source)
        run("git", "fetch", "--quiet", "--depth=1", "--no-tags", "--", repo, REVISION, cwd=source)
        run("git", "-c", "core.autocrlf=false", "checkout", "--quiet", "--detach", REVISION, cwd=source)
        targets = ["aarch64-apple-darwin", "x86_64-apple-darwin"] if mac else ["x86_64-pc-windows-msvc"]
        target_dir = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "canserver"
        outputs = []
        for target in targets:
            run("cargo", "build", "--locked", "--release", "--bin", "canserver",
                "--target-dir", target_dir, "--target", target, cwd=source)
            outputs.append(target_dir / target / "release" / ("canserver" if mac else "canserver.exe"))
        if mac:
            run("lipo", "-create", *outputs, "-output", destination)
            run("lipo", destination, "-verify_arch", "arm64", "x86_64")
            run("codesign", "--force", "--sign", "-", "--timestamp=none", destination)
        else:
            shutil.copy2(outputs[0], destination)
        actual = subprocess.check_output([destination, "--version"], text=True, timeout=10).strip()
        if actual != "canserver " + VERSION:
            sys.exit(f"Expected canserver {VERSION}, got {actual!r}")
        print(f"Verified {actual} from {REVISION}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: python packaging/build-canserver.py OUTPUT")
    build(Path(sys.argv[1]).resolve())
