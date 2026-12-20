# Lineproof User Guide

A plain-English walkthrough for reading your connection health, bookmarking freezes, and exporting private proof for your internet provider.

## 1. First launch and the Overview screen

When you open Lineproof, it immediately monitors your network without requiring administrator or root privileges.

At the top of **Overview**, you see:

- **Status banner:** One plain-English verdict telling you whether your connection looks healthy, whether your home Wi-Fi or router is slowing down, or whether the drop starts outside your home at your ISP.
- **Four quick tiles:**
  - **Internet Ping:** How fast a small test packet travels to the internet (lower is better).
  - **Stability (Jitter):** How steady your ping stays (lower means fewer choppy calls and spikes).
  - **Reliability:** Percentage of probes that returned successfully in the selected window.
  - **Checkpoints:** How many of the 5 connection steps are passing right now (for example, `4/5`).

Below the graph, Lineproof grades everyday readiness for **Video Calls**, **Gaming**, **Streaming**, and **Browsing**.

## 2. Reading the delay graph

The **Internet delay over time** chart shows recent latency samples across `1h`, `24h`, `7d`, or `30d`:

- **Quality zones:** Labeled horizontal bands show **Fast**, **Slow (40+ ms)**, and **High lag (90+ ms)** so you can spot trouble at a glance without memorizing numbers.
- **Live summary sentence:** A one-line plain-English takeaway above the plot highlights peak spikes, dropouts, and router averages.
- **Simple vs. Compare toggle:**
  - **Simple:** Focuses on your overall internet delay curve with a live right-edge pill readout.
  - **Compare:** Overlays **Internet**, **ISP**, and **Router** using distinct line styles and shapes so you can see immediately whether a spike happened at your router or on your provider's line.

## 3. Checking the 5-step connection path

Right next to the graph, the **5-step connection path** breaks every request into five checkpoints:

1. **Your Device:** Your computer's active Wi-Fi or Ethernet link.
2. **Router:** Your home gateway (`192.168.x.x` or similar local address).
3. **ISP Line:** The first provider hop outside your home modem or optical terminal.
4. **Internet:** Global upstream targets measuring overall reachability and loss.
5. **DNS:** Domain lookup latency comparing your system resolver against direct DNS.

Click any step to expand a plain-English explanation of what that step does and what a slowdown there means.

## 4. Bookmarking a lag moment

Whenever a video call freezes, a game spikes, or a page hangs, click **I felt a lag** in the top-right bar:

1. Choose what happened: **Call froze**, **Game lag**, **Page hung**, **Full drop**, or **Custom**.
2. Add an optional note (up to 1,024 characters) such as what app stalled or who was affected.
3. Click **Save lag moment**.

Lineproof pins that timestamp directly onto your timeline alongside its live fault verdict so it carries straight into your exported ISP report.

## 5. Exporting private ISP proof

Click **Export ISP report** in the top-right bar to build an evidence bundle for support or billing disputes:

- **Time window:** Pick `1h`, `24h`, `7d`, or `30d`.
- **Privacy redaction (on by default):** One toggle deterministically masks public IPs, router and hop IPs, MAC addresses, SSIDs, and hostnames across HTML/PDF, CSV, JSON, and the copy-paste escalation script.
- **Bill proration (optional):** Enter your monthly fee, currency, and ISP name to calculate an estimated outage credit.
- **Outputs:**
  - **Print / Save PDF** or **Download A4 HTML/PDF** for an offline printable dossier with zero external fonts or scripts.
  - **Download CSV** for raw time-series records.
  - **Copy script** for a ready-to-paste support ticket message.

## 6. Verifying tamper-evident evidence offline

Every completed incident and rollup appends to a local SHA-256 hash chain (`SHA256(prev_hash || canonical_json(record))`). Anyone can verify that an exported bundle or local SQLite database has not been altered offline:

```bash
lineproofd verify ./dossier-out/evidence.lineproof.json
```

## 7. Quick troubleshooting

- **Sample mode vs. live data:** Use sample mode to explore the interface before live probes accumulate. Live probing runs automatically when Lineproof opens without elevated permissions.
- **Monitoring 24/7 on another machine:** Run `lineproofd` headlessly on a home server, Raspberry Pi, or always-on desktop, then attach the desktop app over your LAN. See [24/7 Server Guide](./SERVER_GUIDE.md).
- **Nothing loads on `http://127.0.0.1:7420`:** Confirm `lineproofd run` is active and check that no other process is bound to port `7420`.
