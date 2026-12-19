# Lineproof - Project Rules & Engineering Contract

- **Locked Project Root:** `/home/matt/Documents/Work/Lineproof`
- **License:** `GPL-3.0-or-later` (always free, zero paywalls, zero telemetry)
- **Architecture:** Dual-mode Rust workspace (`crates/lineproof-core` + `crates/lineproofd` headless daemon/CLI + `src-tauri` Tauri v2 desktop app on Windows, macOS, and Linux) + `ui/` (React + TypeScript + Tailwind + `sardine-design` Tactile Paper Light/Dark UI).

## Core Invariants
1. **Unprivileged by default:** Probing and topology discovery MUST run without root or administrator privileges across Windows, macOS, and Linux.
2. **Localhost-only default:** HTTP/SSE listeners bind strictly to `127.0.0.1:7420` unless the user explicitly enables LAN mode (`--listen`), which requires a locally generated 256-bit pairing token checked in constant time (`subtle::ConstantTimeEq`).
3. **Zero telemetry & zero external CDNs:** No analytics, no crash beacons, no remote fonts or CDN scripts in either the live UI or the offline A4 HTML/PDF Dossier.
4. **Tamper-evident local ledger:** Completed incidents and rollups append to `hash_ledger` (`SHA256(prev_hash || canonical_json(record))`) and verify offline via `lineproofd verify <bundle>`.
5. **1-Click Privacy Redaction:** Redaction mode must deterministically mask public IPs, router/hop IPs, MACs, SSIDs, and hostnames across HTML/PDF, CSV, JSON, and support scripts.
6. **Formal comments & prose:** Follow `sardine-mode` and `sardine-prose` (formal docstrings/invariants only, zero narration, zero AI slop, zero `U+2014` em dashes).

## Active Skills by Phase
- Core workflow & vertical-slice TDD: `sardine-mode`
- UI tokens, components & A4 HTML/PDF Dossier: `sardine-design`
- Real-artifact verification (daemon, browser, PDF, desktop binary): `sardine-verify`
- Security/deslop preflight & diff review: `sardine-review`
- Branches, commits & draft PRs: `sardine-github`
- Public documentation: `sardine-readme`

## Verification Commands
```bash
# Rust tests & lint
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Frontend typecheck, unit tests & build
(cd ui && pnpm typecheck && pnpm test && pnpm build)

# Release builds
cargo build --release -p lineproofd
pnpm tauri build --no-bundle
```

## Milestone Workflow
- Run the exact zero-edit prompt in `docs/roadmap/LOOP_PROMPT.md` on loop across fresh sessions (auto-selects the next eligible milestone from `docs/roadmap/state.json`).
- Prepend `$HOME/.cargo/bin:$HOME/.local/share/mise/shims` to `PATH` in shell commands.
- Always work on a dedicated feature branch (`feat/m<k>-<slug>`); never push directly to `main`.
- Perform an explicit Overlooked-Bug & Edge-Case Sweep before the Proof Gate, validate `docs/roadmap/state.json` via `validate-roadmap.py`, open a Draft PR (`gh pr create --draft`), and stop after strictly ONE milestone with a `<= 15`-line summary.
- Respect the Context-Weight Circuit Breaker (~25-30 turns or Strike-2 -> keep `"in_progress"`, update `.antigravity/state.md`, commit WIP locally, and hand off to a fresh chat).
