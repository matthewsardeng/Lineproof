# Lineproof State Checkpoint

- **Phase:** Bootstrapped (`sardine-launch` v1.1.0, pre-M1)
- **Active Branch:** `main`
- **Next Eligible Milestone:** `M1` (`docs/milestones/M1-toolchain-and-core-brain.md`)
- **Model Tier / Hint:** `planner-executor` (`Orchestrator (Neon High planner + Helium High executor)`)

## Pre-Flight Environment Snapshot (Omarchy Linux)
- Installed: `node v26.13.1`, `pnpm 12.29.0`, `gcc`, `pkg-config`, `openssl`, `webkit2gtk-4.1`, `gh` (`matthewsardeng`)
- Missing (install in M1): Rust toolchain (`rustup` / `cargo`), Linux tray libs (`librsvg`, `libayatana-appindicator` if needed in M4)
- Shell PATH preflight: `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"`

## Milestone Queue (`docs/roadmap/state.json`)
- [ ] M1: Toolchain, Workspace, Fault-Blame Brain & Hash-Chained SQLite Store (`Sequential`)
- [ ] M2: Cross-Platform Unprivileged Prober & Frozen API Contracts (`Sequential`)
- [ ] M3A: Consumer Accountability Suite, Axum API & `lineproofd` (`Parallel-Safe with M3B`, `track=core`)
- [ ] M3B: `sardine-design` Tactile Paper React UI (`Parallel-Safe with M3A`, `track=ui`)
- [ ] M4: Integration, Embedded UI & Tauri v2 Desktop + Tray (`Integration Gate`)
- [ ] M5: 3-OS CI Matrix, `sardine-verify` Proof & Release Polish (`Release Gate`)

## Next Action
Open `/home/matt/Documents/Work/Lineproof` as a separate workspace project (or start a fresh chat) and paste `docs/roadmap/LOOP_PROMPT.md`.
