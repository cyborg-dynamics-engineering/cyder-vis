"""Sign the pair of portable CyderVis builds and print the draft release tag."""
import base64
import hashlib
import os
from pathlib import Path
import re
import sys
import tomllib

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey


def signing_key():
    pem = os.environ.pop("CYDERVIS_UPDATE_SIGNING_KEY", "")
    try:
        key = serialization.load_pem_private_key(pem.encode("ascii"), password=None)
    except (ValueError, TypeError):
        raise SystemExit("Set CYDERVIS_UPDATE_SIGNING_KEY to an Ed25519 private PEM.") from None
    if not isinstance(key, Ed25519PrivateKey):
        raise SystemExit("An Ed25519 signing key is required.")
    public = key.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
    if base64.b64encode(public).decode("ascii") != os.environ.get("CYDERVIS_UPDATE_KEY"):
        raise SystemExit("The signing key does not match the public key used for this build.")
    return key


def sign(folder, notes):
    with Path("Cargo.toml").open("rb") as manifest:
        version = tomllib.load(manifest)["package"]["version"]
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version):
        raise SystemExit("Use a stable Cargo version such as 0.1.1.")
    tag = f"v{version}"
    changelog = Path("CHANGELOG.md").read_text(encoding="utf-8")
    sections = re.split(r"^## ", changelog, flags=re.MULTILINE)[1:]
    matches = [s.split("\n", 1)[1].strip() for s in sections if s.startswith(tag + "\n")]
    if len(matches) != 1 or not matches[0]:
        raise SystemExit(f"Expected one nonempty '## {tag}' section in CHANGELOG.md.")

    expected = {f"cydervis-{version}-{p}" for p in ("linux-x86_64", "windows-x86_64.exe")}
    if {file.name for file in folder.iterdir()} != expected:
        raise SystemExit("Expected exactly one Windows and one Linux executable for this version.")
    key = signing_key()
    signatures = {}
    for name in sorted(expected):
        file = folder / name
        if file.is_symlink() or not file.is_file() or not 0 < file.stat().st_size <= 512 * 1024**2:
            raise SystemExit(f"Invalid release file {name}.")
        with file.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").digest()
        # Match src/updates/install.rs, including both line feeds.
        message = name.encode("ascii") + b"\n" + base64.b64encode(digest) + b"\n"
        signature = key.sign(message)
        key.public_key().verify(signature, message)
        signatures[name] = signature

    notes.write_text(matches[0] + "\n", encoding="utf-8")
    for name, signature in signatures.items():
        with (folder / f"{name}.sig").open("xb") as stream:
            stream.write(signature)
    return tag


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("Usage: sign-updates.py EXECUTABLE_DIRECTORY NOTES_FILE")
    print(sign(Path(sys.argv[1]), Path(sys.argv[2])))
