# M4: Integration, Embedded UI & Tauri v2 Desktop App + System Tray

## Kickoff Header
- **Locked Project Root:** `/home/matt/Documents/Work/Lineproof`
- **Model Tier:** `planner-executor` *(hint: `Orchestrator (Neon High planner + Helium Medium/High executor)`)*
- **Branch:** `feat/m4-desktop-integration` (from updated `main` after BOTH M3A and M3B PRs are merged)
- **Parallel Safety:** `Integration Gate (Sequential)`
- **Active Skills:** `sardine-mode`, `sardine-review`, `sardine-github`
- **Shell PATH Preflight:** `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"`

## Read First
- `.antigravity/state.md`
- `AGENTS.md`
- `docs/PLAN.md` (sections: 2, 3, 4)

## Goal & Observable Outcome
Unify the backend (`M3A`) and frontend (`M3B`) into both runtime targets: embed compiled `ui/dist` inside `lineproofd` (via `rust-embed`) so the ThinkPad/headless daemon serves the full dashboard out of one single binary, AND build the native cross-platform Tauri v2 desktop app (`src-tauri/`) linking `lineproof-core` directly in-process with a system tray companion and clean Local-Engine vs Remote-ThinkPad node switching.

## Files Owned (Scope Boundary)
- Create:
  - `src-tauri/Cargo.toml`
  - `src-tauri/tauri.conf.json`
  - `src-tauri/build.rs`
  - `src-tauri/src/main.rs`
  - `src-tauri/src/lib.rs` (in-process `lineproof-core` runtime, Tauri IPC commands, system tray menu: `Mark Lag Moment`, `Open Lineproof`, `Export 24h Proof`, `Quit`, minimize-to-tray lifecycle)
  - `src-tauri/icons/*` (clean minimal vector-derived Lineproof app & tray icons)
  - `ui/src/lib/tauri-transport.ts` (Tauri IPC adapter implementing `LineproofClient` alongside HTTP/SSE transport for remote ThinkPad nodes)
- Modify:
  - `Cargo.toml` (add `src-tauri` member)
  - `package.json` (wire `tauri:dev`, `tauri:build`, unified build script)
  - `crates/lineproofd/Cargo.toml` & `crates/lineproofd/src/main.rs` (embed `ui/dist` via `rust-embed` with clean fallback if `ui/dist` is absent during `cargo test`)
  - `ui/src/lib/client.ts` (auto-detect Tauri runtime vs browser served by `lineproofd`, plus remote node URL + Bearer token switching)

## Frozen Contracts to Respect
- Zero sidecar process hacks: `src-tauri` links `lineproof-core` directly in-process.
- When switching from Local Engine to a Remote ThinkPad `lineproofd` node, the UI uses the exact same `LineproofClient` interface over HTTP/SSE with the user's pairing Bearer token.
- Minimize-to-tray keeps background probing running unobtrusively without blocking OS shutdown.

## Vertical-Slice TDD Steps
1. Check Linux Tauri tray libraries (`librsvg`, `libayatana-appindicator` / `libappindicator-gtk3`) and install via `pacman` if missing.
2. Wire `rust-embed` into `crates/lineproofd` so `lineproofd run` serves `ui/dist/index.html` + static assets at `/` alongside `/api/*`. Add an integration test verifying `GET /` serves the SPA HTML and `GET /api/status` returns live JSON.
3. Scaffold `src-tauri` with Tauri v2 (`tauri`, `tauri-plugin-shell` or native save dialog if needed), link `lineproof-core` in-process, expose typed IPC commands matching `contracts.rs`, and wire the system tray menu + tooltip updates.
4. Connect `ui/src/lib/tauri-transport.ts` and test both modes: browser against `lineproofd` AND Tauri desktop against in-process `lineproof-core` + remote node connection error handling.

## Overlooked-Bug & Edge-Case Sweep (Mandatory Before Proof Gate)
- Audit for tray lifecycle shutdown hangs, background prober task leaks when switching between Local Engine and Remote ThinkPad node, invalid remote Bearer token recovery, CSP restrictions blocking SSE/downloads inside Tauri WebView, and `ui/dist` missing-asset panics.

## Verification Commands (Must Run Fresh After Final Edit)
```bash
(cd /home/matt/Documents/Work/Lineproof/ui && pnpm typecheck && pnpm test && pnpm build) && \
(cd /home/matt/Documents/Work/Lineproof && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo build --release -p lineproofd && pnpm tauri build --no-bundle)
```

## Context-Weight Circuit Breaker
- If this session exceeds ~25-30 turns or hits Strike-2 on the same assumption: STOP, rewrite `.antigravity/state.md` (`<= 35` lines), commit WIP on `feat/m4-desktop-integration`, and hand off to a fresh chat.

## Exit Gate
1. Overlooked-Bug Sweep completed; UI build, Rust tests/clippy, `lineproofd` release binary, and `pnpm tauri build --no-bundle` all pass fresh after final edit.
2. Run `sardine-review` security/deslop preflight.
3. Update ONLY `M4` to `"status": "done"` in `docs/roadmap/state.json`, check off `M4` in `docs/PLAN.md`, rewrite `.antigravity/state.md` (`<= 35` lines), and run `validate-roadmap.py`.
4. Push `feat/m4-desktop-integration` and open a Draft PR (`gh pr create --draft`) with `## Summary` and exact `## Verification` output.
5. STOP strictly after M4 and return a `<= 15`-line summary (what passed, Draft PR URL, next milestone `M5`).
