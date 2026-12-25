# CyderVis attribution

CyderVis contributors offer the original project under your choice of the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE). Third-party components retain their own terms.

On the desktop, select **? → About CyderVis** to read these credits offline. **Fonts** lists each typeface. **Libraries** lets you search by package name. The **MIT** and **Apache 2.0** tabs contain the project licences.

## Adapted code and tooling

[Ryan Marple’s JacaPlan](https://github.com/Ryan6338/JacaPlan) is the source of adaptations in the [title bar](src/app/titlebar.rs), Wayland window and clipboard handling, [About view](src/app/about.rs), [update client](src/updates.rs), [Windows SDK resource lookup](build.rs) and [release tooling](scripts/). [NOTICE](NOTICE) preserves the MIT licence for those portions.

## Examples and test data

- The [IMU dashboard](examples/imu-dashboard.cydervis) and [IMU inspection project](examples/imu.cydervis) reference the same [Cyder IMU database](examples/imu.dbc). The [Rust generator](examples/gen_dbc.rs) reproduces its message definitions. The [dashboard screenshot](docs/src/images/cydervis_dashboard.png) shows simulated motion.
- The [IMU simulator log](examples/imu-simulator.log) is a synthetic exchange for device 02. Its `GyroFilter.odr_div` value is deliberately 5 against the inspection project's baseline of 4. The [IMU test](src/imu/tests.rs) checks that difference.
- The [MF4 reader fixtures](tests/mf4/) use synthetic frames and signals. The [fixture generator](tests/make_mf4_fixtures.py) uses [python-can](https://github.com/hardbyte/python-can) and [asammdf](https://github.com/danielhrisca/asammdf). The [independent checks](tests/README.md#independent-mf4-verification) also use [cantools](https://github.com/cantools/cantools) for DBC decoding. These Python tools are optional for contributors.

## Desktop fonts

CyderVis uses the [egui default fonts](https://github.com/emilk/egui/tree/af96e0373c18477b77236e2bfc89735af007b1c2/crates/epaint_default_fonts/fonts)
from `epaint_default_fonts` 0.32.3. The notices below accompany the font files
embedded in the application.

- **Ubuntu Light** — Copyright 2011 Canonical Ltd. [Ubuntu Font Licence 1.0](licenses/third-party/egui-default-fonts/UFL.txt)
- **Noto Emoji** — Copyright 2013 Google Inc. All Rights Reserved. [SIL Open Font License 1.1](licenses/third-party/egui-default-fonts/OFL.txt)
- **Hack Regular** — Copyright 2018 Source Foundry Authors. Includes work from DejaVu and Bitstream Vera Sans Mono, copyright 2003 Bitstream Inc. [Hack and Bitstream Vera notices](licenses/third-party/egui-default-fonts/Hack-Regular.txt)
- **Emoji icon font** — Copyright 2014 John Slegers. [MIT licence](licenses/third-party/egui-default-fonts/emoji-icon-font-mit-license.txt)

## Desktop dependencies

[Cargo.lock](Cargo.lock) records exact package versions. The [offline inventory](licenses/desktop.json) contains the licence expressions and notices for the normal dependencies of the Windows (MSVC and GNU) and Linux GNU x86-64 builds. The desktop app embeds this file and the [font notices](licenses/third-party/egui-default-fonts/). The Android preview has a separate dependency set.

The inventory includes notices for ring and BoringSSL, the Mozilla root certificates supplied by webpki-roots under CDLA-Permissive-2.0, tracing-core's bundled spin code and Wayland protocols. The Rust standard library is copyright The Rust Project Developers. See [Rust contributors](https://thanks.rust-lang.org/).

The [inventory script](scripts/desktop-licences.py) reads each locked Cargo
package. Some crates omit their workspace licence files. The supplementary
texts come from [AccessKit](https://github.com/AccessKit/accesskit/blob/daf5fafd63c42f62cc824a1f72e17aff1d102108/LICENSE-MIT),
[egui](https://github.com/emilk/egui/blob/af96e0373c18477b77236e2bfc89735af007b1c2/LICENSE-MIT),
[profiling](https://github.com/aclysma/profiling/blob/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-MIT)
and [clipboard-win](https://github.com/DoumanAsh/clipboard-win/blob/a71229f8eab05000491982a0e6b4b3e66b3e0c6c/LICENSE).
The atspi-proxies crate shares its [atspi workspace](https://github.com/odilia-app/atspi/tree/ef2b4d1b41a9d53a9bb5b484661d712e0d1964e7)
licences. For the Windows GNU import libraries, the script reuses both
licence files from the locked [winapi crate](https://github.com/retep998/winapi-rs).
[Cross CAN](https://github.com/Cyborg-Dynamics-Engineering/cross-can/tree/71f14a3d4bc3601c16332de62fa72aa6688d6b8a)
provides its licence choice in the README and includes both licence files.

## Checking the inventory

Run the check from the repository root with Python 3 and Cargo.

```sh
python3 scripts/desktop-licences.py --check
```

After changing dependencies, run `python3 scripts/desktop-licences.py` and review the changes to [licenses/desktop.json](licenses/desktop.json). If a font notice changed, refresh the corresponding file from the locked font package. Record the upstream source of any new [supplementary licence](licenses/third-party/) here and rerun the check.

## Documentation

The [manual](docs/src/) is built by [mdBook](https://github.com/rust-lang/mdBook). The [documentation workflow](.github/workflows/deploy.yml) pins version 0.5.3. See [Manual credits](docs/src/site-notices.md) for the theme, fonts, scripts and icon notices included with the site. The workflow and notice inventory draw on the JacaPlan manual.
