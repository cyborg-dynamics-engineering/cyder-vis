# CyderVis support

Start with the [offline dashboard](docs/src/index.md#open-your-first-dashboard), [setup guides](INSTALL.md) or [troubleshooting](docs/src/support.md). From the app, choose **Main menu → User manual**. The **?** window includes local build details and licences.

## Report a problem

For ordinary bugs, search the [issue tracker](https://github.com/cyborg-dynamics-engineering/cyder-vis/issues). Open a [new issue](https://github.com/cyborg-dynamics-engineering/cyder-vis/issues/new) if you have a different problem. The **Report an issue** button opens the same form. For suspected vulnerabilities, use [private security reporting](SECURITY.md).

Include the smallest steps that reproduce the problem, what you expected, what happened and whether it happens with **Try dashboard example**. Paste **? → Copy diagnostic information** and tell us whether you used a portable executable, a managed installation or a source build.

| Problem | Useful evidence |
| --- | --- |
| Adapter discovery | Operating system, adapter model, driver or service version, interface state and selected bitrates. On Windows, include a short relevant excerpt of the service log. |
| Missing or late frames | Interface, ID format, clock source, timing rule, capture scope, filter, drop counters and any coverage warning. |
| Decoding or replay | A minimal synthetic DBC and log, the expected value with units and the corresponding frame ID, payload and timestamp. |
| Project or dashboard | A portable example with unrelated files removed, affected widget, view size, scale factor and whether the workspace is split. |
| Crash or update | Steps immediately before the failure, current version, installation type and exact error text. |

Use disposable data on a virtual bus when reproducing faults. Review files, screenshots and logs before sharing them. Remove customer data, proprietary DBC definitions, identifiers, local paths, payloads and credentials. Never attach private signing keys. [Local file locations](docs/src/support.md#local-files) and [the contributor guide](CONTRIBUTING.md) can help you narrow down a report.
