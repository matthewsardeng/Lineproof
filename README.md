<p align="center">
  <img src="./assets/banner-light.svg" alt="Lineproof: Free, private internet fault monitor and tamper-evident ISP proof dossier" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/matthewsardeng/Lineproof/releases"><img src="https://img.shields.io/badge/Releases-16A34A?style=flat&logo=github&logoColor=white" alt="Releases" /></a>
  <a href="./docs/USER_GUIDE.md"><img src="https://img.shields.io/badge/User%20Guide-161616?style=flat&logo=readthedocs&logoColor=white" alt="User Guide" /></a>
  <a href="./docs/SERVER_GUIDE.md"><img src="https://img.shields.io/badge/24%2F7%20Server%20Guide-262626?style=flat&logo=linux&logoColor=white" alt="24/7 Server Guide" /></a>
  <a href="./NOTICE.md"><img src="https://img.shields.io/badge/Third--Party%20Notices-595854?style=flat&logo=opensourceinitiative&logoColor=white" alt="Third-Party Notices" /></a>
</p>

> **Local-First & Private:** Lineproof runs 100% on your device with zero subscriptions, zero telemetry, and no administrator privileges required for probing. One-click privacy redaction masks personal IPs, MACs, SSIDs, and hostnames before you share any report.

## Preview

https://github.com/user-attachments/assets/34264739-3f33-4ec6-a2ba-b254be45b7e6

## What Lineproof Does

- **Pinpoints where lag starts:** Checks your device, home router, ISP line, upstream internet, and DNS resolver continuously so you know whether slowdowns are local Wi-Fi or your provider.
- **Explains your connection in plain English:** Grades readiness for video calls, gaming, streaming, and browsing, with labeled Fast, Slow, and High lag zones on the delay graph.
- **Bookmarks freezes in one click:** Click **I felt a lag** whenever a call stalls or a game spikes to pin that exact moment and verdict onto your timeline.
- **Builds tamper-evident ISP proof:** Exports an offline printable A4 HTML/PDF dossier, raw CSV logs, a ready-to-paste support escalation script, and an optional outage bill proration estimate.
- **Protects personal details before sharing:** Privacy redaction masks public IPs, router and hop IPs, MAC addresses, SSIDs, and hostnames across exported reports, and completed records append to a local SHA-256 hash chain verified offline via `lineproofd verify`.
- **Runs as a desktop app or 24/7 server:** Use the native desktop app with system tray, or run headless `lineproofd` on an always-on machine and connect over your LAN.

## Download & Install

Grab the installer for your operating system from the [GitHub Releases](https://github.com/matthewsardeng/Lineproof/releases) page once a tagged release (`v*`) is published:

1. **Windows:** `.msi` installer (`lineproofd` provided as `.zip`).
2. **macOS:** `.dmg` installer (`lineproofd` provided as `.tar.gz`).
3. **Linux:** `.deb` or `.AppImage` (`lineproofd` provided as `.tar.gz`).

Verify any downloaded file against the release `SHA256SUMS.txt` before installing:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

## Requirements

- **Desktop & Daemon Runtime:** Windows 10/11, macOS 12+, or Linux (Ubuntu 22.04+/24.04+ or equivalent). No root or administrator rights are required for probing.
- **Building from Source:** Rust stable (with `clippy`), Node 22+, `pnpm` 10+, and on Linux the GTK/WebKit desktop libraries (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libxdo-dev`, `libssl-dev`, `patchelf`, `pkg-config`).

## Guides & Docs

- [User Guide](./docs/USER_GUIDE.md): Walkthrough for reading the Overview screen, delay graph, 5-step connection path, lag bookmarks, private exports, and offline hash verification.
- [24/7 Server Guide](./docs/SERVER_GUIDE.md): Setup instructions for Linux `systemd`, macOS `launchd`, Windows Scheduled Task, optional LAN access tokens, and common `lineproofd` CLI commands.
- [Third-Party Notices](./NOTICE.md): Open-source crates, frontend packages, and locally bundled fonts used in Lineproof.

## Running Locally & Verification

```bash
pnpm install --frozen-lockfile
pnpm --dir ui install --frozen-lockfile
pnpm --dir ui build
cargo build --release -p lineproofd
pnpm tauri build --no-bundle
```

To run the full end-to-end verification suite against real compiled artifacts (UI checks, Rust tests and clippy, live `lineproofd` probing and tamper test, headless browser screenshots, A4 PDF export, and desktop binary launch):

```bash
./scripts/verify-lineproof.sh
```

Set `KEEP_ARTIFACTS=1` to inspect generated UI screenshots and rasterized PDF pages under `/tmp/lineproof-verify-*`.

## License

Licensed under the GNU General Public License v3.0 or later (`GPL-3.0-or-later`). See [LICENSE](./LICENSE).
