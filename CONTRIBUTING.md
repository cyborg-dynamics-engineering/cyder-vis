# Contributing to CyderVis

Bug reports, documentation fixes, example projects and code changes are welcome. Report suspected vulnerabilities [privately](SECURITY.md).

## Report a problem

Search [existing issues](https://github.com/cyborg-dynamics-engineering/cyder-vis/issues) first. If you open a new issue, include the smallest set of steps that reproduces the problem, what you expected and what happened.

- Select **? → Copy diagnostic information** for the version, platform and build commit if available. For a source build, include `git rev-parse --short HEAD` and `rustc --version`.
- For dashboard issues, include the widget type, signal, chart span and whether the view was paused or split. Try the [motion dashboard](examples/imu-dashboard.cydervis) with [its DBC](examples/imu.dbc) to separate layout problems from live bus behaviour.
- For live traffic, give the adapter, backend, bitrates, ID format and whether the frames are classic CAN or CAN FD. Include relevant drop counters and the recording scope.
- For file issues, share a small synthetic DBC, project or capture you have permission to publish. Check screenshots, paths, adapter serial numbers, signal names, payloads, saved transmit rows and companion JSON files for sensitive details.

## Work on a change

Follow the [build instructions](README.md#for-developers). Use a branch based on the revision you intend to change. From the repository root, `cargo run --locked` starts the desktop app. The release build puts `cydervis` or `cydervis.exe` in `target/release/`.

| Area | Start here |
| --- | --- |
| Start page and offline example | [Start page](src/app/start.rs), [motion snapshot](src/app/example.rs), [example files](examples/README.md) |
| Windows, split tabs and saved projects | [App](src/app.rs), [workspace](src/app/workspace.rs), [projects](src/app/project.rs) |
| Dashboard widgets, chart scales and history | [Dashboard](src/live/dashboard.rs), [chart](src/live/dashboard/chart.rs), [live data](src/live.rs) |
| Bus handling, scheduling and transmission | [Engine](src/engine.rs), [CAN I/O](src/can_io.rs), [transmit controls](src/transmit.rs) |
| Signal decoding and editing | [CAN parser](src/can_parser.rs), [database maps](src/databases.rs), [DBC tool](src/dbc_tool.rs) |
| Recordings and command-line tools | [Recorder](src/recording.rs), [headless capture](src/engine/headless.rs), [comparison](src/recording/compare.rs) |

## Check your work

The [desktop workflow](.github/workflows/test.yml) builds on Windows, macOS and Linux. For the universal Mac bundle, follow the [macOS instructions](docs/src/getting_started_macos.md#build-and-launch). For a code change, use stable Rust with rustfmt and Clippy.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --release --locked
```

`just check` runs formatting and Clippy. `just test` runs the test suite. The [validation guide](tests/README.md) covers focused tests, optional independent MF4 and DBC checks, and hardware checks.

For a dashboard change, use **Try dashboard example** or `cargo run --locked -- --demo`. Change one chart's time span, split **Receive** below **Dashboard** and save a new project. Reopen it and check both panes, the other chart's time span and the disconnected state. Use the [virtual bus exercise](docs/src/index.md#try-the-dashboard-on-linux) for live updates. Keep transmission tests on a virtual bus or an authorised, isolated bench.

For dependency or font changes, follow the [inventory instructions](ATTRIBUTION.md#checking-the-inventory). The desktop embeds the inventory, font notices, credits and release notes. Verify **? → Libraries** and click the version number after rebuilding.

## Update the manual

Edit [the manual sources](docs/src/) and add new pages to [SUMMARY.md](docs/src/SUMMARY.md). When a tab or control changes, update [Tabs and controls](docs/src/tabs.md) and check the [guided examples](docs/src/guided-examples.md) against the app. Keep root guides and linked headings in sync.

Git LFS tracks PNG, JPG, SVG and GIF files. Capture the current app with simulated data or the [virtual CAN pair](docs/src/index.md#try-the-dashboard-on-linux). Use a short GIF for gestures, put it in a collapsible section and include the steps in text. Check the result on wide and narrow screens with `mdbook serve docs`.

When refreshing the [two-bus sample](docs/src/examples/two-bus.cyderworkspace), use a clean profile with no running CAN interfaces. Start with the built-in dashboard, duplicate it as **Pitch study** and give its upper chart a five-second span. Follow the [filter exercise](docs/src/guided-examples.md#filter-two-views-independently) through step 4, leaving the selections active. Enable two buses, leave Bus 1 on **Dashboard** and export with Bus 2 on **Timing**. Check that the export contains only the example DBC and no device identifiers or transmit drafts. [Reopen it](docs/src/guided-examples.md#reopen-a-two-bus-workspace) in a fresh profile before sharing.

Use [mdBook 0.5.3](https://github.com/rust-lang/mdBook/releases/tag/v0.5.3) and Python 3.11 or later. Run these from the repository root.

```sh
mdbook test docs
mdbook build docs
python3 scripts/check-docs.py
```

The [manual workflow](.github/workflows/deploy.yml) checks local links, anchors, assets and the chapter list. For an mdBook upgrade, review the [site notices](docs/src/site-notices.md) and the archive checksum together.

## Submit a pull request

Describe the problem, the user-visible change and how you tested it. Include platforms covered, any checks skipped and a screenshot for visual changes. Link the relevant issue. Update the manual for changed workflows and [release notes](CHANGELOG.md) for user-visible changes. Keep the version heading format used by the [release workflow](RELEASING.md).

Unless you explicitly state otherwise, contributions intentionally submitted for inclusion in CyderVis, as defined by the [Apache License 2.0](LICENSE-APACHE), are offered under both that licence and the [MIT License](LICENSE-MIT), without additional terms or conditions. Submit only material you have authority to share. Identify third-party sources and their terms, and include the applicable notices.
