# 24/7 Headless Server Guide (`lineproofd`)

Run `lineproofd` continuously on an always-on machine to capture intermittent dropouts even when your laptop is asleep.

By default, `lineproofd` binds strictly to `127.0.0.1:7420` (localhost only), requires no root or administrator rights for probing, and serves the embedded web dashboard directly from a single binary.

## Linux (systemd)

```bash
sudo install -m 0755 lineproofd /usr/local/bin/lineproofd
sudo install -m 0644 deploy/systemd/lineproofd.service /etc/systemd/system/lineproofd.service
sudo systemctl daemon-reload
sudo systemctl enable --now lineproofd
```

The unit file at [deploy/systemd/lineproofd.service](../deploy/systemd/lineproofd.service) runs with `DynamicUser=yes`, `StateDirectory=lineproof`, `NoNewPrivileges=yes`, `ProtectSystem=strict`, `ProtectHome=yes`, and empty Linux capabilities, storing SQLite data under `/var/lib/lineproof/lineproof.db`.

## macOS (launchd)

```bash
sudo install -m 0755 lineproofd /usr/local/bin/lineproofd
cp deploy/launchd/com.lineproof.daemon.plist ~/Library/LaunchAgents/
launchctl load ~/Library/LaunchAgents/com.lineproof.daemon.plist
```

See [deploy/launchd/com.lineproof.daemon.plist](../deploy/launchd/com.lineproof.daemon.plist) for log paths (`/tmp/lineproofd.out.log`, `/tmp/lineproofd.err.log`) and listen settings.

## Windows (Scheduled Task)

From the extracted directory containing `target\release\lineproofd.exe`, run PowerShell as your normal user:

```powershell
powershell -ExecutionPolicy Bypass -File .\deploy\windows\install-task.ps1
```

See [deploy/windows/install-task.ps1](../deploy/windows/install-task.ps1). It registers a user-level task (`LineproofDaemon`) storing data under `%LOCALAPPDATA%\Lineproof`.

## Optional LAN access

To let the Lineproof desktop app or another device on your home network connect to a headless `lineproofd` node, pass `--listen 0.0.0.0:7420` (or your LAN IP). Non-loopback listeners always require a locally generated 256-bit bearer token verified in constant time:

```bash
lineproofd token rotate
lineproofd token show
lineproofd run --listen 0.0.0.0:7420
```

Keep the token private on your home network and avoid exposing port `7420` directly to the public internet.

## Common CLI commands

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
