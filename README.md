<p align="center">
  <img src="./assets/banner.png" alt="Lineproof: private internet lag monitor and tamper-evident ISP proof dossier" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/matthewsardeng/Lineproof/releases"><img src="https://img.shields.io/badge/Releases-16A34A?style=flat&logo=github&logoColor=white" alt="Releases" /></a>
  <a href="./docs/USER_GUIDE.md"><img src="https://img.shields.io/badge/User%20Guide-161616?style=flat&logo=readthedocs&logoColor=white" alt="User Guide" /></a>
  <a href="./docs/SERVER_GUIDE.md"><img src="https://img.shields.io/badge/24%2F7%20Server%20Guide-262626?style=flat&logo=linux&logoColor=white" alt="24/7 Server Guide" /></a>
  <a href="./NOTICE.md"><img src="https://img.shields.io/badge/Third--Party%20Notices-595854?style=flat&logo=opensourceinitiative&logoColor=white" alt="Third-Party Notices" /></a>
</p>

> **Local-first and private:** Lineproof runs 100% on your device with zero subscriptions, zero telemetry, and no administrator privileges required. One-click redaction masks personal IPs, MACs, SSIDs, and hostnames before export.

## Preview

https://github.com/user-attachments/assets/d2ecee1a-50bd-4536-8fa2-24947ab15aa0

## What Lineproof does

- **Pinpoints where lag starts:** Monitors your device, router, ISP line, upstream internet, and DNS continuously so you know whether slowdowns are local Wi-Fi or your provider.
- **Explains your connection plainly:** Grades readiness for calls, gaming, streaming, and browsing with Fast, Slow, and High lag zones.
- **Bookmarks freezes in one click:** Click **I felt a lag** whenever a call stalls or a game spikes to pin that moment onto the timeline.
- **Exports tamper-evident ISP proof:** Generates a printable A4 HTML/PDF dossier, CSV logs, a support escalation script, and an optional bill proration estimate.
- **Protects personal details:** Redacts IPs, MACs, SSIDs, and hostnames on export and seals records into a local SHA-256 hash chain verified offline via `lineproofd verify`.
- **Runs as a desktop app or 24/7 server:** Use the native desktop app with tray support, or run headless `lineproofd` over your LAN.

## Download and install

Grab the installer for your OS from [GitHub Releases](https://github.com/matthewsardeng/Lineproof/releases) once a tagged release (`v*`) is published:

<table>
  <thead>
    <tr>
      <th width="260" align="left">Platform</th>
      <th width="500" align="left">Desktop</th>
      <th width="500" align="left">Headless daemon</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Windows</strong></td>
      <td><code>.msi</code> installer</td>
      <td><code>.zip</code></td>
    </tr>
    <tr>
      <td><strong>macOS</strong></td>
      <td><code>.dmg</code> installer</td>
      <td><code>.tar.gz</code></td>
    </tr>
    <tr>
      <td><strong>Linux</strong></td>
      <td><code>.deb</code>, <code>.AppImage</code></td>
      <td><code>.tar.gz</code></td>
    </tr>
  </tbody>
</table>

Verify downloads against `SHA256SUMS.txt` before installing:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

## Requirements

- **Runtime:** Windows 10/11, macOS 12+, or Linux (Ubuntu 22.04+/24.04+ or equivalent). No root or admin rights required for probing.
- **Source builds:** Rust stable (with `clippy`), Node 22+, `pnpm` 10+, and GTK/WebKit dev libraries on Linux.

## Guides

- **User guide:** Overview screen, delay graph, 5-step path, lag bookmarks, and offline hash checks ([docs/USER_GUIDE.md](./docs/USER_GUIDE.md)).
- **24/7 server guide:** Linux `systemd`, macOS `launchd`, Windows Scheduled Task, LAN tokens, and `lineproofd` commands ([docs/SERVER_GUIDE.md](./docs/SERVER_GUIDE.md)).
- **Third-party notices:** Crates, frontend packages, and bundled fonts ([NOTICE.md](./NOTICE.md)).

<details>
<summary>Building from source and verification</summary>

```bash
pnpm install --frozen-lockfile
pnpm --dir ui install --frozen-lockfile
pnpm --dir ui build
cargo build --release -p lineproofd
pnpm tauri build --no-bundle
```

Run the full end-to-end verification suite against real compiled artifacts:

```bash
./scripts/verify-lineproof.sh
```

Set `KEEP_ARTIFACTS=1` to inspect generated UI screenshots and rasterized PDF pages under `/tmp/lineproof-verify-*`.

</details>

## License

Licensed under `GPL-3.0-or-later`. See [LICENSE](./LICENSE).
