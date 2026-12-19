# Lineproof State Checkpoint

- **Phase:** Phase A Foundation Complete (M2 done, awaiting Draft PR merge)
- **Active Branch:** `feat/m2-prober-and-contracts` (commit `d7fda1c`)
- **Next Eligible Milestones (Parallel after M2 merge):** `M3A` (`track=core`) and `M3B` (`track=ui` in `git worktree ../Lineproof-wt-m3b`)
- **Model Hints:** `M3A`: `Orchestrator (Neon High planner + Helium High executor)`; `M3B`: `Helium (High)`

## Environment Snapshot (Omarchy Linux)
- Installed: `rustc 1.100.1`, `cargo 1.100.1`, `clippy 0.1.100`, `rustfmt`, `node v26.13.1`, `pnpm 12.29.0`, `tracepath`, `ip`, `gcc`, `pkg-config`, `openssl`, `webkit2gtk-4.1`, `gh` (`matthewsardeng`)
- Shell PATH preflight: `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"`

## Milestone Queue (`docs/roadmap/state.json`)
- [x] M1: Toolchain, Workspace, Fault-Blame Brain & Hash-Chained SQLite Store (`fd313a6`, merged)
- [x] M2: Cross-Platform Unprivileged Prober & Frozen API Contracts (`d7fda1c`, awaiting PR merge)
- [ ] M3A: Consumer Accountability Suite, Axum API & `lineproofd` (`Parallel-Safe with M3B`, `track=core`)
- [ ] M3B: `sardine-design` Tactile Paper React UI (`Parallel-Safe with M3A`, `track=ui`)
- [ ] M4: Integration, Embedded UI & Tauri v2 Desktop + Tray (`Integration Gate`)
- [ ] M5: 3-OS CI Matrix, `sardine-verify` Proof & Release Polish (`Release Gate`)

## Latest Verification
- `cargo test --workspace`: 43 passed, 0 failed, 1 ignored (`lineproof-core` unit tests)
- `live_linux_unprivileged_probe_smoke`: 1 passed (gw `2.02ms`, isp `2.68ms`, anycast `23.11ms`, `sys_dns` `5.23ms`, `direct_dns` `6.93ms`)
- `cargo clippy --workspace --all-targets -- -D warnings`: passed, 0 warnings
- `preflight-diff.py`: 0 errors, 0 warnings

## Next Action
Merge M2 Draft PR into `main`, pull `main`, and launch `M3A` (`track=core`) and `M3B` (`track=ui` in a separate worktree) in parallel.
