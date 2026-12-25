# Build CyderVis for release

## Download a portable build

1. Open [Build CyderVis for release](https://github.com/cyborg-dynamics-engineering/cyder-vis/actions/workflows/build-release.yml) in GitHub Actions. Choose **Run workflow**, select the branch or tag and start the run.
2. After the checks and release builds finish, open the run summary. Under **Artifacts**, download the Windows or Linux x86-64 ZIP. Both downloads are available for 14 days.
3. Extract the ZIP. Each contains the versioned executable, its SHA-256 checksum in `SHA256SUMS`, the source revision in `BUILD.txt`, the changelog and licence notices. On Linux, run `sha256sum -c SHA256SUMS` and `chmod +x cydervis-*-linux-x86_64` in the extracted folder. On Windows, compare `Get-FileHash .\cydervis-*.exe` with `SHA256SUMS`.

This manual build runs without signing credentials and creates no tags or releases.
Use the signed workflow below for distribution through the in-app updater.

## Prepare a signed desktop release

[Prepare signed desktop release](../.github/workflows/desktop-release.yml) runs
manually on `main`. It reuses the [desktop build](../.github/workflows/build-release.yml),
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

1. Choose a new stable version, update `Cargo.toml` and `Cargo.lock`, and add a matching section to [CHANGELOG.md](../CHANGELOG.md). For example, the heading for version `0.1.1` is `## v0.1.1`. The section supplies the release notes. Use a fresh tag for each release.
2. Once the reviewed changes are on `main`, choose **Actions → Prepare signed desktop release → Run workflow** on `main`. Check the commit and both builds before approving the signing job.
3. Open the [draft release](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases). Verify the target commit, tag, notes and four assets. Each executable needs its own adjacent `.sig` file.

   | Platform | Example executable |
   | --- | --- |
   | Windows x86-64 | `cydervis-0.1.1-windows-x86_64.exe` |
   | Linux x86-64 | `cydervis-0.1.1-linux-x86_64` |

4. Test the executables in separate writable directories. Set the executable bit on Linux. After review, publish a stable release marked **Latest**. Check from an older signed portable build that the version button offers the new version and that a restart launches it.

### What the updater verifies

[The signer](../scripts/sign-updates.py) checks the key pair and signs one
message per executable. The message contains the exact release filename, a line
feed, the standard base64 encoding of the executable's SHA-256 digest, and a
final line feed. The adjacent `.sig` contains the raw 64-byte Ed25519 signature.
[The updater](../src/updates/install.rs) checks that signature before replacing
the installed file. These signatures are separate from operating system code
signing.
