<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/banner-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="./assets/banner-light.svg" />
    <img src="./assets/banner-light.svg" width="100%" alt="Lineproof: free, open-source internet fault monitor and ISP accountability dossier" />
  </picture>
</p>

<p align="center">
  Free, open-source internet fault monitor and ISP accountability dossier for Windows, macOS, Linux, and 24/7 headless servers. Zero subscriptions, zero telemetry, and no administrator privileges required for probing.
</p>

<p align="center">
  <a href="https://github.com/matthewsardeng/Lineproof/releases"><img src="https://img.shields.io/badge/Releases-3a6300?style=flat&logo=github&logoColor=white" alt="Releases" /></a>
  <a href="./docs/PLAN.md"><img src="https://img.shields.io/badge/Architecture-0c1410?style=flat&logo=readthedocs&logoColor=white" alt="Architecture" /></a>
  <a href="./deploy/systemd/lineproofd.service"><img src="https://img.shields.io/badge/Systemd%20Service-44544c?style=flat&logo=linux&logoColor=white" alt="Systemd Service" /></a>
</p>

## What Lineproof does

- **Pinpoints where lag starts:** Runs lightweight unprivileged probes across your link, router, ISP first hop, upstream backbone, and DNS resolver so you know whether the fault is local Wi-Fi or your provider.
- **Translates metrics into plain English:** Grades readiness for video calls, gaming, streaming, and browsing, and lets you bookmark a lag moment on demand with one click.
- **Builds ISP accountability evidence:** Exports an offline printable A4 HTML/PDF dossier, raw CSV logs, a copy-paste support escalation script, and an optional monthly bill proration estimate.
- **Protects privacy before sharing:** One-click redaction masks public IPs, router and hop IPs, MAC addresses, SSIDs, and hostnames across exported files.
- **Detects tampered evidence:** Appends completed incidents and rollups to a local SHA-256 hash chain that verifies offline with `lineproofd verify`.
- **Runs as a desktop app or 24/7 server:** Use the native desktop app with system tray, or run `lineproofd` headlessly on an always-on machine and attach the desktop app over your LAN.

## Download and install

Download the installer for your operating system from the [GitHub Releases](https://github.com/matthewsardeng/Lineproof/releases) page once a tagged release (`v*`) is published:

- **Windows:** `.msi` installer (`lineproofd` archive provided as `.zip`)
- **macOS:** `.dmg` installer (`lineproofd` archive provided as `.tar.gz`)
- **Linux:** `.deb` or `.AppImage` (`lineproofd` archive provided as `.tar.gz`)

Verify any downloaded file against the release `SHA256SUMS.txt` before installing:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

## 24/7 headless server setup

By default, `lineproofd` binds strictly to `127.0.0.1:7420` (localhost only) and serves the embedded web dashboard directly from the single binary.

### Linux (systemd)

```bash
sudo install -m 0755 lineproofd /usr/local/bin/lineproofd
sudo install -m 0644 deploy/systemd/lineproofd.service /etc/systemd/system/lineproofd.service
sudo systemctl daemon-reload
sudo systemctl enable --now lineproofd
```

The provided unit runs with `DynamicUser=yes`, `NoNewPrivileges=yes`, and empty Linux capabilities, storing its SQLite database under `/var/lib/lineproof`.

### macOS (launchd)

```bash
sudo install -m 0755 lineproofd /usr/local/bin/lineproofd
cp deploy/launchd/com.lineproof.daemon.plist ~/Library/LaunchAgents/
launchctl load ~/Library/LaunchAgents/com.lineproof.daemon.plist
```

### Windows (Scheduled Task)

Run PowerShell as your normal user from the extracted directory:

```powershell
powershell -ExecutionPolicy Bypass -File .\deploy\windows\install-task.ps1
```

### Optional LAN access

To let the desktop app or another device on your home network read a headless `lineproofd` node, pass `--listen 0.0.0.0:7420` (or your LAN IP). Non-loopback listeners always require a 256-bit bearer token checked in constant time:

```bash
lineproofd token rotate
lineproofd token show
lineproofd run --listen 0.0.0.0:7420
```

<details>
<summary>Common CLI commands</summary>

```bash
# Run headless daemon on localhost (default 127.0.0.1:7420)
lineproofd run --db ./lineproof.db

# Print current connectivity summary
lineproofd status --db ./lineproof.db

# Bookmark a lag moment
lineproofd mark --db ./lineproof.db --tag call_froze --note "Zoom audio froze"

# Export a redacted 24-hour dossier bundle to ./dossier-out
lineproofd dossier --db ./lineproof.db --window 24h --redact --monthly-fee 1699 --currency PHP --out ./dossier-out

# Verify a database or exported evidence bundle offline
lineproofd verify ./dossier-out/evidence.lineproof.json
```

</details>

## Requirements

- **Runtime:** Windows 10/11, macOS 12+, or Linux (Ubuntu 22.04+/24.04+ or equivalent). No root or administrator rights are required for probing.
- **Building from source:** Rust stable (with `clippy`), Node 22+, `pnpm` 10+, and on Linux the GTK/WebKit desktop libraries (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libxdo-dev`, `libssl-dev`, `patchelf`, `pkg-config`).

## Building from source

```bash
pnpm install --frozen-lockfile
pnpm --dir ui install --frozen-lockfile
pnpm --dir ui build
cargo build --release -p lineproofd
pnpm tauri build --no-bundle
```

## Verification

Run the end-to-end verification harness against real compiled artifacts (UI checks, Rust tests and clippy, live `lineproofd` probing and tamper test, headless Chromium UI screenshots and keyboard checks, A4 PDF dossier rendering, and native desktop binary launch):

```bash
./scripts/verify-lineproof.sh
```

Set `KEEP_ARTIFACTS=1` to inspect generated UI screenshots and rasterized PDF pages under `/tmp/lineproof-verify-*`.

## License

Licensed under [GPL-3.0-or-later](./LICENSE).
