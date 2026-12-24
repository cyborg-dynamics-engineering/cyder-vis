# CyderVis acknowledgements

CyderVis is distributed under the [MIT licence](LICENSE-MIT) or the [Apache
License, Version 2.0](LICENSE-APACHE), at your option. Third-party components
retain their own terms.

The title bar, Wayland window and clipboard handling, About view, update
client and release tooling draw on [JacaPlan](https://github.com/Ryan6338/JacaPlan).
The [project notice](NOTICE) includes Ryan Marple's MIT licence for the adapted
code and scripts.

## Desktop fonts

CyderVis uses the [egui default fonts](https://github.com/emilk/egui/tree/af96e0373c18477b77236e2bfc89735af007b1c2/crates/epaint_default_fonts/fonts)
from `epaint_default_fonts` 0.32.3. The notices below accompany the font files
embedded in the application.

- **Ubuntu Light** — Copyright 2011 Canonical Ltd. [Ubuntu Font Licence 1.0](licenses/third-party/egui-default-fonts/UFL.txt)
- **Noto Emoji** — Copyright 2013 Google Inc. All Rights Reserved. [SIL Open Font License 1.1](licenses/third-party/egui-default-fonts/OFL.txt)
- **Hack Regular** — Copyright 2018 Source Foundry Authors. Includes work from DejaVu and Bitstream Vera Sans Mono, copyright 2003 Bitstream Inc. [Hack and Bitstream Vera notices](licenses/third-party/egui-default-fonts/Hack-Regular.txt)
- **Emoji icon font** — Copyright 2014 John Slegers. [MIT licence](licenses/third-party/egui-default-fonts/emoji-icon-font-mit-license.txt)

## Desktop dependencies

The [licence inventory](licenses/desktop.json) covers the normal dependencies
of the Windows and Linux x86-64 executables. About CyderVis also makes these
texts available offline. The inventory includes notices for BoringSSL, the
Mozilla root certificates bundled by webpki-roots and the Wayland protocols.
The Rust standard library is copyright The Rust Project Developers.

The [inventory script](scripts/desktop-licences.py) reads each locked Cargo
package. Some crates omit their workspace licence files. The supplementary
texts come from [AccessKit](https://github.com/AccessKit/accesskit/blob/daf5fafd63c42f62cc824a1f72e17aff1d102108/LICENSE-MIT),
[egui](https://github.com/emilk/egui/blob/af96e0373c18477b77236e2bfc89735af007b1c2/LICENSE-MIT),
[profiling](https://github.com/aclysma/profiling/blob/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-MIT)
and [clipboard-win](https://github.com/DoumanAsh/clipboard-win/blob/a71229f8eab05000491982a0e6b4b3e66b3e0c6c/LICENSE).
The atspi-proxies crate shares its [atspi workspace](https://github.com/odilia-app/atspi/tree/ef2b4d1b41a9d53a9bb5b484661d712e0d1964e7)
licences. [Cross CAN](https://github.com/Cyborg-Dynamics-Engineering/cross-can/tree/71f14a3d4bc3601c16332de62fa72aa6688d6b8a)
provides its licence choice in the README and includes both licence files.

After changing dependencies, run `python scripts/desktop-licences.py` and
review the generated inventory. Run `python scripts/desktop-licences.py --check`
to verify the inventory and the bundled font notices against the locked packages.
