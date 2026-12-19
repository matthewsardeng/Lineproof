# Lineproof State Checkpoint

- **Phase:** Bootstrapped (pre-M1)
- **Active Branch:** `main` (bootstrap commit ready)
- **Next Milestone:** `M1` (`docs/milestones/M1-toolchain-and-core-brain.md`)
- **Recommended Model for M1:** `Orchestrator (Neon)`

## Pre-Flight Environment Snapshot (Omarchy Linux)
- Installed: `node v26.13.1`, `pnpm 12.29.0`, `gcc`, `pkg-config`, `openssl`, `webkit2gtk-4.1`, `gh` (`matthewsardeng`)
- Missing (install in M1): Rust toolchain (`rustup` / `cargo`), Linux tray libs (`librsvg`, `libayatana-appindicator` if needed for M4)

## Milestone Progress
- [ ] M1: Toolchain, Workspace, Fault-Blame Brain & Hash-Chained SQLite Store (`Sequential`)
- [ ] M2: Cross-Platform Unprivileged Prober & Frozen API Contracts (`Sequential`)
- [ ] M3A: Consumer Accountability Suite, Axum API & `lineproofd` (`Parallel-Safe with M3B`)
- [ ] M3B: `sardine-design` Tactile Paper React UI (`Parallel-Safe with M3A`)
- [ ] M4: Integration, Embedded UI & Tauri v2 Desktop + Tray (`Integration Gate`)
- [ ] M5: 3-OS CI Matrix, `sardine-verify` Proof & Release Polish (`Release Gate`)

## Next Action
Open a fresh chat (in `Work/Lineproof` sidebar project or `Work/`) with `Orchestrator (Neon)` and run:
`@docs/milestones/M1-toolchain-and-core-brain.md execute this milestone`
