# Lineproof Master Implementation Plan

## 1. Mission & Product Identity

**Lineproof** (formerly `NetPulse`) is a free-forever (`GPL-3.0-or-later`), zero-paywall, zero-telemetry internet fault-blame guardian and consumer ISP accountability suite for **Windows, macOS, Linux, and 24/7 headless servers (such as a ThinkPad Ubuntu Server)**.

Five core pillars differentiate Lineproof from PingPlotter, Ookla Speedtest, Fing, and SmokePing:
1. **Deterministic 5-Layer Fault-Blame Engine:** Separates `Local Wi-Fi/Link` vs `Router` vs `ISP First Hop` vs `Upstream Backbone` vs `ISP DNS` using unprivileged probes (< 0.1% background bandwidth, zero root/UAC prompts).
2. **Human Activity Readiness & "I Felt a Lag!" Marker:** Translates RTT, jitter, and burst packet loss into 4 plain-English grades (`Video Calls`, `Gaming`, `Streaming`, `Browsing`) and bookmarks a `+/- 60s` forensic window on demand.
3. **Consumer Accountability Dossier:** Offline printable A4/Letter HTML-to-PDF Dossier (`sardine-design` document standard), copy-paste Tier-1/Tier-2 ISP escalation script, optional monthly-bill proration calculator, raw CSV/JSON logs, SHA-256 tamper-evident hash chain (`lineproofd verify`), and 1-click Privacy Redaction.
4. **Dual-Mode Unified Rust Core:** `lineproof-core` compiles directly into both `lineproofd` (tiny headless daemon with embedded UI for 24/7 ThinkPad/servers) and `src-tauri` (native Win/macOS/Linux desktop app + system tray that runs in-process OR attaches to a remote 24/7 `lineproofd` node over LAN).
5. **Tactile Instrument Aesthetic (`sardine-design`):** Reversible Light & Dark Tactile Paper tokens, WCAG 2.2 AA contrast & keyboard navigation, Calm default view + toggleable Forensic view.

---

## 2. System Architecture

```mermaid
flowchart TB
    subgraph Core["crates/lineproof-core"]
        Platform["PlatformNetwork\n(linux / macos / windows)"]
        Probe["5-Layer Unprivileged Prober"]
        Blame["Fault-Blame + Activity Grader"]
        Store["SQLite WAL + SHA-256 Hash Ledger"]
        Report["A4 Dossier + Script + Proration + Redactor"]
        Api["Axum HTTP + SSE API"]
    end

    subgraph Runtime["Dual-Mode Targets"]
        Daemon["crates/lineproofd\nHeadless CLI/Daemon + Embedded ui/dist"]
        Desktop["src-tauri (Tauri v2)\nNative Desktop + Tray + Local/Remote Node"]
    end

    subgraph Frontend["ui/ (React + TS + Tailwind + sardine-design)"]
        UI["Calm View + Forensic View + Sheets"]
    end

    Platform --> Probe --> Blame --> Store
    Store --> Report
    Store --> Api
    Report --> Api
    Core --> Daemon
    Core --> Desktop
    Frontend --> Daemon
    Frontend --> Desktop
```

---

## 3. Frozen Contracts (Shared Seam for Parallel Tracks `M3A || M3B`)

These contracts are implemented in `M1` and finalized in `M2` (`docs/contracts/api-v1.json` + `ui/src/types/api.ts`) before `M3A` and `M3B` branch in parallel.

### Domain Enums
- `FaultDomain` (`snake_case`): `healthy | local_link | router | isp_access | upstream_backbone | dns_resolver | total_offline`
- `ReadinessGrade` (`snake_case`): `smooth | risky | disrupted`
- `LinkType` (`snake_case`): `ethernet | wifi | unknown`
- `MomentTag` (`snake_case`): `call_froze | game_lag | page_hung | full_drop | custom`

### SQLite WAL Tables (`crates/lineproof-core/src/store.rs`)
- `probe_samples (id, ts_ms, fault_domain, link_type, gateway_ip, gateway_ms, gateway_lost, isp_hop_ip, isp_hop_ms, isp_hop_lost, anycast_ms, anycast_jitter_ms, anycast_loss_pct, sys_dns_ms, direct_dns_ms, verdict_text)`
- `incidents (id, start_ts_ms, end_ts_ms, duration_s, fault_domain, peak_loss_pct, peak_rtt_ms, router_healthy, summary)`
- `user_moments (id, ts_ms, tag, note, linked_incident_id, verdict_snapshot_json)`
- `hash_ledger (seq, created_ts_ms, record_type, payload_json, prev_hash, entry_hash)`

### HTTP + SSE Endpoints (`127.0.0.1:7420` default; Bearer token when `--listen` is non-loopback)
- `GET /api/status` -> `{ online, fault_domain, avg_rtt_ms, loss_1h_pct, outages_24h }` (`HomeDock`-compatible)
- `GET /api/v1/snapshot` -> current 5-node chain, verdict banner, `ActivityReadiness`, node metadata (`mode`, `version`, `uptime_s`)
- `GET /api/v1/timeline?window=1h|24h|7d|30d` -> sampled series, outage bands, user moment pins, percentile summary (`p50/p95/p99`)
- `GET /api/v1/incidents?window=24h|7d|30d` -> incident list
- `GET /api/v1/moments?window=24h|7d|30d` -> marked lag moments
- `POST /api/v1/moments` -> `{ tag, note? }` -> created moment with linked forensic snapshot
- `POST /api/v1/dossier` -> `{ window, redact, monthly_fee?, currency?, isp_name? }` -> `{ html, csv, bundle_json, support_script, proration, ledger_fingerprint }`
- `GET /api/v1/verify` -> `{ valid, entries_checked, head_hash, first_broken_seq? }`
- `GET /api/v1/stream` -> SSE pushing `snapshot` events on each probe tick

---

## 4. Milestone Roadmap (`sardine-launch`)

| Done | Milestone | Phase / Parallelism | Recommended Model | Card |
| :-: | :--- | :--- | :--- | :--- |
| [x] | **M1:** Toolchain, Workspace, Fault-Blame Brain & Hash-Chained SQLite Store | Phase A (Sequential) | `Orchestrator (Neon)` | [M1-toolchain-and-core-brain.md](./milestones/M1-toolchain-and-core-brain.md) |
| [x] | **M2:** Cross-Platform Unprivileged Prober & Frozen API Contracts | Phase A (Sequential) | `Orchestrator (Neon)` | [M2-unprivileged-prober-and-contracts.md](./milestones/M2-unprivileged-prober-and-contracts.md) |
| [x] | **M3A:** Consumer Accountability Suite, Axum API & `lineproofd` CLI/Daemon | Phase B (Parallel-Safe with M3B) | `Orchestrator (Neon)` | [M3A-accountability-and-daemon.md](./milestones/M3A-accountability-and-daemon.md) |
| [ ] | **M3B:** `sardine-design` Tactile Paper React UI (Calm + Forensic + Sheets) | Phase B (Parallel-Safe with M3A) | `Helium (High)` | [M3B-tactile-paper-ui.md](./milestones/M3B-tactile-paper-ui.md) |
| [ ] | **M4:** Integration, Embedded UI & Tauri v2 Desktop App + System Tray | Phase C (Integration Gate) | `Orchestrator (Neon)` | [M4-integration-and-tauri-desktop.md](./milestones/M4-integration-and-tauri-desktop.md) |
| [ ] | **M5:** 3-OS CI Matrix, `sardine-verify` Real-Artifact Proof & Release Polish | Phase C (Release Gate) | `Orchestrator (Neon)` | [M5-verify-ci-and-release.md](./milestones/M5-verify-ci-and-release.md) |

---

## 5. Re-Plan Triggers
- Rust toolchain or Linux Tauri system tray dependencies fail cleanly installing on Omarchy Linux.
- Unprivileged ISP Hop-2 discovery exhibits NAT/firewall edge cases requiring an alternate fallback strategy.
- Embedding `ui/dist` across both `lineproofd` (`rust-embed`) and `src-tauri` introduces build-order issues needing a dedicated workspace build script.
