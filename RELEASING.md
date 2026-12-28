# Build CyderVis for release

This guide covers the Rust desktop app on Windows and Linux x86-64 and on Apple Silicon and Intel Macs. To install an existing build, see [INSTALL.md](INSTALL.md). Android development is separate.

## Check a candidate

Windows and macOS build `canserver` from the exact Git revision in [build-canserver.py](packaging/build-canserver.py). The script fetches that commit into a temporary checkout and uses its lockfile. For an offline build, set `CYDERVIS_CAN_UTILS_SOURCE` to the absolute path of a local Git repository containing that commit and cache the Cargo dependencies.

Keep [compatible external versions](packaging/cyder-can-utils-versions.txt) in ascending order. The last entry must match the bundled server. Review the licence notices in `licenses/canserver.txt` when changing the pin. Build Windows with the [documented PowerShell commands](docs/src/getting_started_windows.md#build-and-launch) so the server is embedded in the portable executable and the installer. Check both packages with `CYDERVIS_CANSERVER` unset.

1. Choose a fresh stable version. Update the package version in [Cargo.toml](Cargo.toml) and [web/Cargo.toml](web/Cargo.toml), refresh the lockfile with `cargo check` and review the diff. Update the examples of versioned filenames in the installation guides. Add one matching `## vX.Y.Z` section to [CHANGELOG.md](CHANGELOG.md). Its contents appear in the app and on the release page.
2. Pull Git LFS objects. Run the [local checks](CONTRIBUTING.md#check-your-work), [manual checks](CONTRIBUTING.md#update-the-manual) and `python3 scripts/desktop-licences.py --check`. Confirm that the [Windows, macOS and Linux checks](.github/workflows/test.yml) pass for the intended commit, including independent MF4 read-back.
3. Try the portable packages on all three platforms in clean, writable folders. Compare **? → Copy diagnostic information** with the expected revision. Open the version panel, review its notes and check the offline library and font notices.
4. Choose **Try dashboard example → Open** and verify that the switches change the current readings and GPS updates. Choose **Interface → Stop demonstration**, then **Open snapshot**, check 10° pitch and 20° roll, edit one chart, split **Receive** below **Dashboard** and save a project. Reopen it offline. Verify that the layout and DBC are present, the recorded snapshot is gone and transmission is disarmed.
5. Follow the [recorder and comparison exercises](examples/README.md) and the [platform checks](tests/README.md) on an authorised bench. Inspect the final capture and drop counters. Record which adapters, clocks and drivers were tested. Disclose any gaps before approving publication.

## Download a portable build

1. Open [Build CyderVis for release](https://github.com/cyborg-dynamics-engineering/cyder-vis/actions/workflows/build-release.yml) in GitHub Actions. Choose **Run workflow**, select the branch or tag and start the run.
2. After the checks and release builds finish, open the run summary. Under **Artifacts**, download the Windows or Linux x86-64 artifact or the universal macOS artifact. All three are available for 14 days.
3. Extract the artifact. The macOS artifact includes a universal app ZIP, `SHA256SUMS` and `BUILD.txt`. Check the ZIP with `shasum -a 256 -c SHA256SUMS`, extract it and verify the app with `codesign --verify --deep --strict CyderVis.app`. Check the bundled server with `CyderVis.app/Contents/MacOS/cydervis canserver --version`. Each Windows and Linux artifact contains an installer, the versioned portable executable, their SHA-256 checksums in `SHA256SUMS`, the source revision in `BUILD.txt`, the [quick start](packaging/START-HERE.txt), three [example files](examples/README.md), the changelog and licence notices. On Linux, run `sha256sum -c SHA256SUMS` and `chmod +x cydervis-*-linux-x86_64` in the extracted folder. On Windows, compare `Get-FileHash .\cydervis-*.exe` with `SHA256SUMS`.

The build needs no signing credentials and creates no tags or releases. The Windows job installs and uninstalls the per-user Inno Setup package in a disposable profile. The Linux job checks the Debian payload, dependencies, launcher and project associations. Both packages use the same executable as the corresponding portable download.

[Tests on pull requests and main](.github/workflows/test.yml) use the same build workflow. Before upload, [the executable check](scripts/check-desktop.py) verifies the version, compares a log with itself, simulates recording and reads back every frame with python-can. The Windows job also checks the file properties. Reproduce this after building with `python scripts/check-desktop.py target/release/cydervis` (append `.exe` on Windows) using the [MF4 test environment](tests/README.md#independent-mf4-verification).

## Prepare a signed desktop release

[The build workflow](.github/workflows/build-release.yml) embeds the Ed25519 public key in [packaging/desktop-release.pub](packaging/desktop-release.pub). Always reuse the matching private PEM. Store it and a secure backup outside the checkout. Changing this public key requires a fresh trusted installation for existing users. Never commit a private key.

### Publish a reviewed main build

1. Set the version, update the [installation links](INSTALL.md) and [manual](docs/src/updates.md), and complete the candidate checks. Merge into `main` and identify the successful [Test](.github/workflows/test.yml) **push** run for the exact commit on `main`. Keep the artifact ZIPs and test all three platforms.
2. Extract the ZIPs into separate directories. Check the three `SHA256SUMS` files against their downloads and combine the five entries in a single file. Run `python3 -I scripts/test-release.py` with Python 3.11 or later and the cryptography package. The tests use a disposable key.
3. On the signing machine check out the tested main commit. Set `VERSION` without the v, `RUN_ID` to the numeric Test run ID, `SUMS` to the combined file and `SIGNING_KEY_FILE` to the private PEM path. Review the notes and the target commit. Run the following commands in Bash.

```bash
set -euo pipefail
message=$(mktemp)
python3 -I scripts/sign-updates.py prepare "$RUN_ID" "$SUMS" "$SIGNING_KEY_FILE" > "$message"
git tag -a "v$VERSION" -F "$message" HEAD
git tag -n20 "v$VERSION"
```

4. **Pushing the annotated tag publishes the release.** When ready, run `git push origin "refs/tags/v$VERSION"`. The annotation contains the run ID and five detached signatures. [Publish verified desktop release](.github/workflows/publish-release.yml) checks the tagged source, run, signatures and draft uploads, publishes the release as latest and verifies GitHub's asset digests. The five downloads, five signature files and `SHA256SUMS` must all be present.
5. If a transient error occurred before draft creation, retry with the same annotated tag via **Run workflow** on main while the artifacts remain available. If a draft exists, inspect and verify its uploads before publishing it. Never move a published tag.

### Optional draft with environment signing

Create a protected GitHub environment named `desktop-release` restricted to main. Store the matching private PEM as its `CYDERVIS_UPDATE_SIGNING_KEY` secret. Run [Prepare signed desktop release](.github/workflows/desktop-release.yml) manually on main. This alternative builds, signs and creates a draft for review. Verify the eleven files, installation, update and removal before publishing it as latest. A lightweight tag does not authorise automatic publication.

### Publish the manual and check recovery

[Web app and manual](.github/workflows/deploy.yml) builds and tests the static WebAssembly workspace and mdBook on pull requests. Pushes to main publish the manual and the tested app bundle to GitHub Pages. A manual run on main with **Publish the verified web app and manual** does the same. The [app manifest](https://cyborg-dynamics-engineering.github.io/cyder-vis/app/build.json) records the source commit, Actions run and checksums.

Each push to main also deploys the exact tested app artifact to [Cloudflare](https://app.cydervis.com/) after Pages succeeds. The `cydervis-app` GitHub environment allows only the main branch. Set its `CLOUDFLARE_ACCOUNT_ID` variable and `CLOUDFLARE_API_TOKEN` secret. Grant **Individual Workers Editor** only for the `cydervis-app` Worker. No DNS, account-wide or website access is required. Pull requests run the file checks without credentials. The deployment checks the main revision before activation and verifies every public file. A manual run on main with publishing enabled also deploys to Cloudflare.

Check **Open web app** and **Try the demo** on the product page. Exercise a local log, the vehicle switches, search and the [published manual](https://cyborg-dynamics-engineering.github.io/cyder-vis/). Test both directions with an isolated WebUSB pair, then check Stop All TX, reload and log export.

To reproduce the static build, install the `wasm32-unknown-unknown` Rust target, wasm-bindgen-cli 0.2.130, Node 24 and mdBook 0.5.3. Run `mdbook build docs`, `python3 scripts/build-web.py`, `node scripts/test-web.mjs` and `python3 scripts/check-docs.py` in order. Serve `docs/book` and open `/app/`. Only the static build is public. The loopback server and its private link stay on the operator’s computer.

If a check fails, leave the draft unpublished. For a fault found after publication, warn users on the release page, pause further rollout and prepare a corrected build with a higher version and a fresh tag. Keep a known-good executable and project backup available for [manual recovery](INSTALL.md#upgrade-or-remove). Never replace published binaries or signatures under the same tag.

### What the updater verifies

[The signer](scripts/sign-updates.py) checks the key pair and signs one
message per installer, executable or universal app ZIP. The message contains the exact release filename, a line
feed, the standard base64 encoding of the file's SHA-256 digest, and a
final line feed. The adjacent `.sig` contains the raw 64-byte Ed25519 signature.
[The updater](src/updates/install.rs) checks that signature before replacing
the installed file. These signatures are separate from operating system code
signing.
