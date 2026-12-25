# Build CyderVis for release

This guide covers the Rust desktop app on Windows and Linux x86-64. To install an existing build, see [INSTALL.md](INSTALL.md). Android development is separate.

## Check a candidate

1. Choose a fresh stable version. Update the package version in [Cargo.toml](Cargo.toml), refresh the lockfile with `cargo check` and review the diff. Update the examples of versioned filenames in the installation guides. Add one matching `## vX.Y.Z` section to [CHANGELOG.md](CHANGELOG.md). Its contents appear in the app and on the release page.
2. Pull Git LFS objects. Run the [local checks](CONTRIBUTING.md#check-your-work), [manual checks](CONTRIBUTING.md#update-the-manual) and `python3 scripts/desktop-licences.py --check`. Confirm that the [Windows and Linux checks](.github/workflows/test.yml) pass for the intended commit, including independent MF4 read-back.
3. Try the portable packages on both platforms in clean, writable folders. Compare **? → Copy diagnostic information** with the expected revision. Open the version panel, review its notes and check the offline library and font notices.
4. Choose **Try dashboard example → Open**. Check 10° pitch and 20° roll, edit one chart, split **Receive** below **Dashboard** and save a project. Reopen it offline. Verify that the layout and DBC are present, the recorded snapshot is gone and transmission is disarmed.
5. Follow the [recorder and comparison exercises](examples/README.md) and the [platform checks](tests/README.md) on an authorised bench. Inspect the final capture and drop counters. Record which adapters, clocks and drivers were tested. Disclose any gaps before approving publication.

## Download a portable build

1. Open [Build CyderVis for release](https://github.com/cyborg-dynamics-engineering/cyder-vis/actions/workflows/build-release.yml) in GitHub Actions. Choose **Run workflow**, select the branch or tag and start the run.
2. After the checks and release builds finish, open the run summary. Under **Artifacts**, download the Windows or Linux x86-64 ZIP. Both downloads are available for 14 days.
3. Extract the ZIP. Each contains the versioned executable, its SHA-256 checksum in `SHA256SUMS`, the source revision in `BUILD.txt`, the [quick start](packaging/START-HERE.txt), three [example files](examples/README.md), the changelog and licence notices. On Linux, run `sha256sum -c SHA256SUMS` and `chmod +x cydervis-*-linux-x86_64` in the extracted folder. On Windows, compare `Get-FileHash .\cydervis-*.exe` with `SHA256SUMS`.

This manual build runs without signing credentials and creates no tags or releases.
Use the signed workflow below for distribution through the in-app updater.

[Tests on pull requests and main](.github/workflows/test.yml) use the same build workflow. Before upload, [the executable check](scripts/check-desktop.py) verifies the version, compares a log with itself, simulates recording and reads back every frame with python-can. The Windows job also checks the file properties. Reproduce this after building with `python scripts/check-desktop.py target/release/cydervis` (append `.exe` on Windows) using the [MF4 test environment](tests/README.md#independent-mf4-verification).

## Prepare a signed desktop release

[Prepare signed desktop release](.github/workflows/desktop-release.yml) runs
manually on `main`. It reuses the [desktop build](.github/workflows/build-release.yml),
signs both executables and prepares a [GitHub release draft](https://cli.github.com/manual/gh_release_create).
Publishing that draft is a separate decision.

### Configure signing once

Use a dedicated Ed25519 key for CyderVis. Keep the private key and its backup
outside any checkout. Existing installations trust the public key compiled into
their executable, so switching keys requires a new trusted installation.

On a trusted machine with Bash and OpenSSL 3, start in a private directory.
This creates a new key and prints only the base64 public key.

```bash
(
  set -euo pipefail
  umask 077
  mkdir cydervis-signing
  cd cydervis-signing
  openssl genpkey -algorithm ED25519 -out release.pem
  openssl pkey -in release.pem -pubout -outform DER | tail -c 32 | openssl base64 -A
  printf '\n'
)
```

1. Save the single output line as the **repository variable** `CYDERVIS_UPDATE_KEY`. It encodes the 32 raw public key bytes.
2. Create a [GitHub environment](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments) named `desktop-release`. Restrict deployment to `main` and configure release reviewers where available.
3. Save the entire contents of `release.pem`, including its header and footer, as the **environment secret** `CYDERVIS_UPDATE_SIGNING_KEY`. Only the signing step receives this secret. Never include it in files distributed to users, build output or logs.

### Prepare and review a draft

1. Complete [Check a candidate](#check-a-candidate). Confirm the target tag is unused and the candidate has the intended notes.
2. Once the reviewed changes are on `main`, choose **Actions → Prepare signed desktop release → Run workflow** on `main`. Check the commit and both builds before approving the signing job.
3. Open the [draft release](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases). Verify the target commit, tag, notes and four assets. Each executable needs its own adjacent `.sig` file.

   | Platform | Example executable |
   | --- | --- |
   | Windows x86-64 | `cydervis-0.1.1-windows-x86_64.exe` |
   | Linux x86-64 | `cydervis-0.1.1-linux-x86_64` |

4. Test the executables in separate writable directories. Set the executable bit on Linux. After review, publish a stable release marked **Latest**. Check from an older signed portable build that the version button offers the new version and that a restart launches it.

### Publish the manual and check recovery

Run [Manual](.github/workflows/deploy.yml) on `main` with **Publish the verified manual** enabled when the corresponding desktop version is available. Check the [published home page](https://cyborg-dynamics-engineering.github.io/cyder-vis/), search, screenshots and the app’s **User manual** link.

If a check fails, leave the draft unpublished. For a fault found after publication, warn users on the release page, pause further rollout and prepare a corrected build with a higher version and a fresh tag. Keep a known-good executable and project backup available for [manual recovery](INSTALL.md#upgrade-or-remove). Never replace published binaries or signatures under the same tag.

### What the updater verifies

[The signer](scripts/sign-updates.py) checks the key pair and signs one
message per executable. The message contains the exact release filename, a line
feed, the standard base64 encoding of the executable's SHA-256 digest, and a
final line feed. The adjacent `.sig` contains the raw 64-byte Ed25519 signature.
[The updater](src/updates/install.rs) checks that signature before replacing
the installed file. These signatures are separate from operating system code
signing.
