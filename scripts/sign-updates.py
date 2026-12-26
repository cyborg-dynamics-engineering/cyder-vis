"""Sign the five CyderVis downloads locally or in a protected Actions environment.

Adapted from JacaPlan's release tooling. See NOTICE. Only detached signatures
and the reviewed run ID go in the annotated tag. The private key stays local.
"""
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import sys
import tomllib

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey


def require(condition, message):
    if not condition:
        raise SystemExit(message)


VERSION = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
require(re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", VERSION), "Expected a stable version.")
TAG = f"v{VERSION}"
PREFIX = f"cydervis-{VERSION}-"
DOWNLOADS = {
    "Windows installer": PREFIX + "windows-x86_64-setup.exe",
    "Linux Debian package": PREFIX + "linux-x86_64.deb",
    "macOS universal app": PREFIX + "macos-universal.zip",
    "Windows portable": PREFIX + "windows-x86_64.exe",
    "Linux portable": PREFIX + "linux-x86_64",
}
FILES = set(DOWNLOADS.values())
PUBLIC = base64.b64decode(Path("packaging/desktop-release.pub").read_text().strip(), validate=True)
VERIFY = Ed25519PublicKey.from_public_bytes(PUBLIC)


def key_from(pem):
    try:
        key = serialization.load_pem_private_key(pem, password=None)
    except (ValueError, TypeError):
        raise SystemExit("Expected an Ed25519 private PEM.") from None
    require(isinstance(key, Ed25519PrivateKey), "Expected an Ed25519 private PEM.")
    public = key.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
    require(public == PUBLIC, "Signing key does not match the public key in the app.")
    return key


def payload(name, digest):
    # Match src/updates/install.rs, including both line feeds.
    return name.encode("ascii") + b"\n" + base64.b64encode(digest) + b"\n"


def digest(file):
    require(file.is_file() and not file.is_symlink() and 0 < file.stat().st_size <= 512 * 1024**2,
            f"Invalid artifact {file.name}.")
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").digest()


def file_hashes(folder):
    require({p.name for p in folder.iterdir()} == FILES, "Expected both installers, both portables and the universal Mac ZIP.")
    return {name: digest(folder / name) for name in sorted(FILES)}


def sign(key, hashes):
    return {name: key.sign(payload(name, value)) for name, value in hashes.items()}


def finish(folder, notes, hashes, signatures):
    for name, value in hashes.items():
        VERIFY.verify(signatures[name], payload(name, value))
    changelog = Path("CHANGELOG.md").read_text(encoding="utf-8")
    sections = [part[len(TAG):].strip() for part in re.split(r"^## ", changelog, flags=re.M)[1:]
                if part.startswith(TAG + "\n")]
    require(len(sections) == 1 and sections[0], f"Missing or repeated notes for {TAG}.")
    root = f"https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/{TAG}/"
    tools = (Path(__file__).resolve().parents[1] / "packaging/cyder-can-utils-versions.txt").read_text().splitlines()[-1]
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", tools), "Invalid Cyder CAN Utils release.")
    links = [f"[{label}]({root}{name})" for label, name in DOWNLOADS.items()]
    Path(notes).write_text(
        "## Install CyderVis\n\n" + " · ".join(links[:3]) +
        "\n\n**Portable downloads**  \n" + " · ".join(links[3:]) +
        "\n\nThe universal Mac app runs on Apple Silicon and Intel. It is ad-hoc signed and has no Apple notarization. "
        f"Windows and macOS include canserver v{tools}. No separate Cyder CAN Utils installation is required.\n\n"
        "The Linux builds target Ubuntu 24.04 or compatible systems. Windows Setup installs "
        "for the current user. Windows may show an unknown publisher warning. "
        "The detached Ed25519 signatures are separate from operating system code signing. "
        f"[Installation and verification](https://github.com/cyborg-dynamics-engineering/cyder-vis/blob/{TAG}/INSTALL.md)\n\n"
        "## What's new\n\n" + sections[0] + "\n", encoding="utf-8")
    for name, signature in signatures.items():
        (folder / (name + ".sig")).write_bytes(signature)
    (folder / "SHA256SUMS").write_text("".join(f"{value.hex()}  {name}\n" for name, value in hashes.items()))


def prepare(run, checksums, key_file):
    require(re.fullmatch("[1-9][0-9]*", run), "Invalid build run ID.")
    hashes = {}
    for line in Path(checksums).read_text().splitlines():
        match = re.fullmatch(r"([a-f0-9]{64})  (\S+)", line)
        require(match and match[2] in FILES and match[2] not in hashes, "Invalid checksum list.")
        hashes[match[2]] = bytes.fromhex(match[1])
    require(set(hashes) == FILES, "Missing checksums.")
    signed = sign(key_from(Path(key_file).read_bytes()), hashes)
    signatures = {name: base64.b64encode(sig).decode("ascii") for name, sig in signed.items()}
    print(f"CyderVis {TAG}\n")
    print(json.dumps({"run": int(run), "signatures": signatures}, sort_keys=True))


def manifest(path):
    require(os.environ["RELEASE_TAG"] == TAG, "Tag and Cargo version differ.")
    data = json.loads(Path(path).read_text())
    require(type(data["run"]) is int and data["run"] > 0, "Invalid run ID.")
    require(set(data["signatures"]) == FILES, "Missing or unexpected signatures.")
    return data


def confirm(path, folder, draft):
    latest = json.loads(Path(path).read_text())
    require(latest["tag_name"] == TAG and latest["draft"] == draft and not latest["prerelease"],
            "Unexpected release tag or publication state.")
    expected = FILES | {name + ".sig" for name in FILES} | {"SHA256SUMS"}
    require(len(latest["assets"]) == len(expected) and {a["name"] for a in latest["assets"]} == expected,
            "Unexpected release assets.")
    for asset in latest["assets"]:
        file = folder / asset["name"]
        require(asset["state"] == "uploaded" and file.stat().st_size == asset["size"]
                and asset["digest"] == "sha256:" + digest(file).hex(), f"Invalid upload of {file.name}.")
    print(f"Verified {TAG} with all {len(expected)} files.")


if __name__ == "__main__":
    command, *args = sys.argv[1:]
    if command == "prepare":
        prepare(*args)
    elif command == "check":
        print(manifest(args[0])["run"])
    elif command == "verify":
        data = manifest(args[0])
        folder = Path(args[1])
        signatures = {name: base64.b64decode(sig, validate=True) for name, sig in data["signatures"].items()}
        finish(folder, args[2], file_hashes(folder), signatures)
    elif command == "draft":
        key = key_from(os.environ.pop("CYDERVIS_UPDATE_SIGNING_KEY", "").encode("ascii"))
        folder = Path(args[0])
        hashes = file_hashes(folder)
        finish(folder, args[1], hashes, sign(key, hashes))
        print(TAG)
    elif command in ("check-draft", "confirm"):
        confirm(args[0], Path(args[1]), command == "check-draft")
    else:
        raise SystemExit("Expected prepare, check, verify, draft, check-draft or confirm.")
