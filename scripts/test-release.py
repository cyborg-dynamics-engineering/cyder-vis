"""Exercise both signing paths without accessing the real private key."""
import base64
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

SCRIPT = Path(__file__).with_name("sign-updates.py").resolve()
TAG = "v1.2.3"
NAMES = ["cydervis-1.2.3-" + suffix for suffix in
         ("linux-x86_64", "linux-x86_64.deb", "windows-x86_64.exe", "windows-x86_64-setup.exe",
          "macos-universal.zip")]


def run(*args, success=True, **env):
    result = subprocess.run([sys.executable, "-I", SCRIPT, *args], check=False, capture_output=True,
                            text=True, env={**os.environ, "RELEASE_TAG": TAG, **env})
    if (result.returncode == 0) != success:
        sys.exit(f"Unexpected result for {args[0]}: {result.stderr}")
    return result.stdout.strip()


def check():
    key = Ed25519PrivateKey.generate()
    pem = key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
                            serialization.NoEncryption())
    Path("test.pem").write_bytes(pem)
    public = key.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
    Path("packaging").mkdir()
    Path("packaging/desktop-release.pub").write_bytes(base64.b64encode(public))
    Path("Cargo.toml").write_text('[package]\nversion = "1.2.3"\n')
    Path("CHANGELOG.md").write_text(f"## {TAG}\n\nNew features\n\n## v1.0.0\n\nOld features\n")
    checksums = ""
    for name in NAMES:
        for folder in [Path("draft"), Path("verified")]:
            folder.mkdir(exist_ok=True)
            (folder / name).write_bytes(name.encode())
        checksums += hashlib.sha256(name.encode()).hexdigest() + "  " + name + "\n"
    Path("sums").write_text(checksums)
    message = run("prepare", "123", "sums", "test.pem")
    Path("manifest").write_text(message.split("\n\n")[1])
    assert run("check", "manifest") == "123"
    run("check", "manifest", success=False, RELEASE_TAG="v1.2.4")
    Path("sums").write_text(checksums + checksums)
    run("prepare", "123", "sums", "test.pem", success=False)
    changed = Path("verified") / "cydervis-1.2.3-macos-universal.zip"
    changed.write_bytes(b"edited")
    run("verify", "manifest", "verified", "notes", success=False)
    assert not Path("notes").exists()
    changed.write_bytes(changed.name.encode())
    run("verify", "manifest", "verified", "notes")
    assert run("draft", "draft", "article", CYDERVIS_UPDATE_SIGNING_KEY=pem.decode()) == TAG
    assert Path("article").read_bytes() == Path("notes").read_bytes()
    notes = Path("notes").read_text()
    assert "include canserver v" in notes and "install [Cyder CAN Utils" not in notes
    assert "Old features" not in notes and all(name in notes for name in NAMES)
    assert len(list(Path("verified").iterdir())) == 11
    assets = []
    for item in Path("verified").iterdir():
        assert item.read_bytes() == (Path("draft") / item.name).read_bytes()
        assets.append(dict(name=item.name, state="uploaded", size=item.stat().st_size,
                           digest="sha256:" + hashlib.sha256(item.read_bytes()).hexdigest()))
    def upload(draft):
        Path("metadata").write_text(json.dumps(dict(tag_name=TAG, draft=draft, prerelease=False, assets=assets)))
    upload(True)
    run("check-draft", "metadata", "verified")
    run("confirm", "metadata", "verified", success=False)
    upload(False)
    run("confirm", "metadata", "verified")
    assets[0]["digest"] = "sha256:bad"
    upload(False)
    run("confirm", "metadata", "verified", success=False)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        os.chdir(work)
        check()
    print("Verified installer, Mac ZIP and portable signatures, notes and release metadata.")
