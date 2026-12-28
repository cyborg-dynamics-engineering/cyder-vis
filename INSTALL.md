# Install CyderVis

[Open the web app](https://app.cydervis.com/) without installing CyderVis. For live CAN, [check WebUSB compatibility](docs/src/cli.md#connect-to-a-live-bus).

For the desktop app, choose one download from [CyderVis v0.3.1](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/tag/v0.3.1).

| Platform | Installer | Optional portable download |
| --- | --- | --- |
| [Windows x86-64](docs/src/getting_started_windows.md) | [Windows Setup](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.3.1/cydervis-0.3.1-windows-x86_64-setup.exe) | [Standalone EXE](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.3.1/cydervis-0.3.1-windows-x86_64.exe) |
| [Linux x86-64](docs/src/getting_started_linux.md) | [Debian package](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.3.1/cydervis-0.3.1-linux-x86_64.deb) | [Standalone binary](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.3.1/cydervis-0.3.1-linux-x86_64) |
| [macOS Apple Silicon and Intel](docs/src/getting_started_macos.md) | [Universal app ZIP](https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/download/v0.3.1/cydervis-0.3.1-macos-universal.zip) | — |

**macOS** — Extract the ZIP and move **CyderVis.app** to Applications. The app is ad-hoc signed and has no Apple notarization.

The Mac app, Windows installer and Windows portable executable include `canserver` for live classic CAN. No separate Cyder CAN Utils installation is required. Hardware-specific drivers may still be needed.

**Windows** — Run `cydervis-0.3.1-windows-x86_64-setup.exe` to install for the current user. Setup adds a Start menu shortcut, offers a desktop shortcut and registers both file types under **Open with**. Windows may report an unknown publisher because the installer does not have an Authenticode certificate.

**Linux** — On Ubuntu 24.04 or a compatible amd64 system, run the following in the download directory. Then open CyderVis from the applications menu or run `cydervis`.

```sh
sudo apt install ./cydervis-0.3.1-linux-x86_64.deb
```

**Portable** — Save the standalone executable in a writable folder. On Windows open the EXE directly. On Linux run `chmod +x cydervis-0.3.1-linux-x86_64` and then `./cydervis-0.3.1-linux-x86_64`. The Linux builds target glibc 2.39. For an older distribution, [build locally](docs/src/getting_started_linux.md#build-and-launch).

## Check a download

Compare `sha256sum FILE`, `shasum -a 256 FILE` on macOS or `Get-FileHash FILE` with the matching line in the release's `SHA256SUMS`. Each of the five downloads also has a detached Ed25519 signature. To verify it, use a trusted copy of [the release public key](packaging/desktop-release.pub), OpenSSL 3 and Bash. Keep the original filename and change `file` to match the download.

```bash
set -eo pipefail
file=cydervis-0.3.1-linux-x86_64.deb
{ printf '\x30\x2a\x30\x05\x06\x03\x2b\x65\x70\x03\x21\x00'; openssl base64 -d -in desktop-release.pub; } > public.der
printf '%s\n%s\n' "$file" "$(openssl dgst -sha256 -binary "$file" | openssl base64 -A)" > message.txt
openssl pkeyutl -verify -pubin -keyform DER -inkey public.der -rawin -in message.txt -sigfile "$file.sig"
```

## Start without an adapter

1. Open CyderVis from your launcher or run the portable executable. For an Actions ZIP, extract it first and read `START-HERE.txt`.
2. You can dismiss the CAN tools prompt for offline use.
3. Choose **Try dashboard example → Open**. If an interface is listed, disconnect and find the example in the top-left menu. Use single-bus mode. Confirm the **Simulated · Offline** status. [Follow a sample from the chart into Trace](docs/src/index.md#open-your-first-dashboard).
4. Open your own `.cydervis` project from the main menu. Keep the associated DBCs in their original relative locations. Save changes under a new name while testing an upgrade.

The offline viewer, editor and example do not require a CAN driver. For live use, follow the platform instructions above. Only transmit on an authorised isolated bench or a virtual interface.

## Upgrade or remove

Keep a backup of your projects, databases and recordings. A file exported with **Export portable copy** includes only the DBCs you selected. Captures, sidecars and machine preferences are separate.

On macOS, close CyderVis and replace the entire app in Applications, or move it to the Trash to uninstall it. On Windows run the newer installer to refresh the installation, or remove CyderVis from **Settings → Apps → Installed apps**. On Linux install the newer `.deb` with APT or run `sudo apt remove cydervis`. Uninstalling leaves your projects and preferences in place.

Follow [Install and update](docs/src/updates.md) to update a signed portable build. To replace one manually, stop recording and transmission, disconnect, save changes, close the app and place the new executable in a separate folder. Verify your projects before deleting a previous build. To remove a portable copy, close it and delete its executable. [Local preferences and data](docs/src/support.md#local-files) remain on disk. On Linux, see [Linux dock icon](docs/src/support.md#linux-dock-icon) for the two Wayland integration files.
