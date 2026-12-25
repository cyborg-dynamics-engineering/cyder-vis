# Reporting a vulnerability in CyderVis

Keep vulnerability details out of public issues, pull requests and **Report an issue** in the app.

## Contact the maintainers privately

Open [CyderVis security advisories](https://github.com/cyborg-dynamics-engineering/cyder-vis/security/advisories) and choose **Report a vulnerability** if available.

If the button is missing, use an existing private contact with a maintainer. If you have no private contact, [ask for a private reporting channel](https://github.com/cyborg-dynamics-engineering/cyder-vis/issues/new) in a public issue. Include only the request for a contact method. Wait for a private channel before sharing the affected feature, files, logs or reproduction steps.

## What to include privately

- CyderVis version or commit, operating system, and whether you used a portable release, local build or preview. The desktop **? → Copy diagnostic information** button provides version and platform details.
- The affected operation, preconditions, expected behaviour and observed impact. Mention whether a file, connected adapter, running CAN service or user action is required.
- Minimal steps using disposable data. A synthetic project, DBC, candump log or MF4 excerpt is useful for file handling reports. For transmission issues, include the selected bus and the state of **Stop All TX**, the connection and any armed rows.
- Any workaround you have already verified, and a way to reach you privately.

Use a virtual interface or isolated test equipment you are authorised to operate. Do not reproduce a problem on a vehicle or production network. Remove customer data, private signal definitions, identifying payloads, serial numbers, local paths and credentials from attachments. Never send private signing keys.

For ordinary crashes, setup questions and feature requests, follow the [contribution guide](CONTRIBUTING.md#report-a-problem).
