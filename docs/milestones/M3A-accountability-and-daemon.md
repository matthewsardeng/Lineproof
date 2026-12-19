# M3A: Consumer Accountability Suite, Axum API & Headless `lineproofd`

## Kickoff Header
- **Locked Project Root:** `/home/matt/Documents/Work/Lineproof`
- **Model Tier:** `planner-executor` *(hint: `Orchestrator (Neon High planner + Helium High executor)`)*
- **Branch:** `feat/m3a-accountability-daemon` (from updated `main` after M2 merge)
- **Parallel Safety:** `Parallel-Safe with M3B (track=core; run M3B in git worktree ../Lineproof-wt-m3b)`
- **Active Skills:** `sardine-mode`, `sardine-design` (for A4 HTML/PDF Dossier contract), `sardine-review`, `sardine-github`
- **Shell PATH Preflight:** `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"`

## Read First
- `.antigravity/state.md`
- `AGENTS.md`
- `docs/PLAN.md` (section 3)
- `docs/contracts/api-v1.json`
- `/home/matt/.gemini/config/skills/sardine-design/references/document-template.html`

## Goal & Observable Outcome
Build the complete Consumer Accountability Suite (`dossier_html`, `script_gen`, `proration`, `redactor`, `verify`), the localhost-first Axum HTTP + SSE server with constant-time opt-in LAN bearer token auth, the full headless `lineproofd` CLI/daemon binary, and cross-platform service deploy configs (`systemd`, `launchd`, Windows logon task).

## Files Owned (Scope Boundary)
- Create:
  - `crates/lineproof-core/src/report/mod.rs`
  - `crates/lineproof-core/src/report/dossier_html.rs`
  - `crates/lineproof-core/src/report/script_gen.rs`
  - `crates/lineproof-core/src/report/proration.rs`
  - `crates/lineproof-core/src/report/redactor.rs`
  - `crates/lineproof-core/src/report/verify.rs`
  - `crates/lineproof-core/src/api.rs`
  - `crates/lineproof-core/src/auth.rs`
  - `deploy/systemd/lineproofd.service`
  - `deploy/launchd/com.lineproof.daemon.plist`
  - `deploy/windows/install-task.ps1`
- Modify:
  - `crates/lineproof-core/src/lib.rs`
  - `crates/lineproof-core/Cargo.toml`
  - `crates/lineproofd/Cargo.toml`
  - `crates/lineproofd/src/main.rs`
- Do NOT touch: `ui/**`, `src-tauri/**`, `docs/contracts/api-v1.json`.

## Frozen Contracts to Respect
- Match every route, status code, and JSON field in `crates/lineproof-core/src/contracts.rs` and `docs/contracts/api-v1.json`.
- A4 Dossier HTML MUST follow `sardine-design` Section 3 (`#ffffff` `.page`, `@page { size: A4; margin: 0; }`, crisp `1px` hairlines, tabular metrics strip, `[1]` numbered sections, zero external CDNs, inline SVG timeline/hop chart, SHA-256 fingerprint footer, zero `U+2014` em dashes).
- LAN security: default bind `127.0.0.1:7420`; non-loopback bind requires Bearer token validated via `subtle::ConstantTimeEq`.

## Vertical-Slice TDD Steps
1. Write failing tests for `redactor.rs` (proves zero public/private IPs, MACs, SSIDs, or hostnames leak across HTML, CSV, JSON, and script), `proration.rs` (exact downtime-hour proration math), `script_gen.rs` (explicitly cites verified router health + ISP hop failures), and `verify.rs` (intact `.lineproof.json` returns `VALID`; 1-byte tamper returns `INVALID`). Implement `report/*` to green.
2. Write failing Axum integration tests in `api.rs` covering `/api/status`, `/api/v1/snapshot`, `/api/v1/timeline`, `POST /api/v1/moments`, `POST /api/v1/dossier`, `/api/v1/verify`, `/api/v1/stream` (SSE), localhost open access, and LAN mode rejecting missing/wrong bearer token with `401` while accepting valid token. Implement `auth.rs` and `api.rs` to green.
3. Implement `lineproofd` CLI subcommands (`run`, `status`, `mark`, `dossier`, `verify`, `token rotate`) and service files in `deploy/`.
4. Run release build of `lineproofd` and test `run`, `status`, `mark`, `dossier --redact`, and `verify` against a temporary SQLite DB.

## Overlooked-Bug & Edge-Case Sweep (Mandatory Before Proof Gate)
- Audit for HTML/SVG XSS injection in user notes/ISP names inside `dossier_html.rs`, timing leaks in Bearer token auth, unredacted IPv6/MAC/hostname leaks in Privacy Mode, SSE subscriber memory leaks on disconnect, and graceful shutdown (`SIGINT`/`SIGTERM`).

## Verification Commands (Must Run Fresh After Final Edit)
```bash
(cd /home/matt/Documents/Work/Lineproof && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo build --release -p lineproofd)
```

## Context-Weight Circuit Breaker
- If this session exceeds ~25-30 turns or hits Strike-2 on the same assumption: STOP, rewrite `.antigravity/state.md` (`<= 35` lines), commit WIP on `feat/m3a-accountability-daemon`, and hand off to a fresh chat.

## Exit Gate
1. Overlooked-Bug Sweep completed; `cargo test --workspace`, `cargo clippy`, `cargo build --release -p lineproofd`, and live CLI `dossier` + `verify` smoke test pass fresh after final edit.
2. Run `sardine-review` security/deslop preflight (check constant-time auth, zero secret leaks, formal comments only).
3. Update ONLY `M3A` to `"status": "done"` in `docs/roadmap/state.json`, check off `M3A` in `docs/PLAN.md`, rewrite `.antigravity/state.md` (`<= 35` lines), and run `validate-roadmap.py`.
4. Push `feat/m3a-accountability-daemon` and open a Draft PR (`gh pr create --draft`) with `## Summary` and exact `## Verification` output.
5. STOP strictly after M3A and return a `<= 15`-line summary (what passed, Draft PR URL, next milestone).
