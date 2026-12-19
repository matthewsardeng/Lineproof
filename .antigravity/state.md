# Lineproof State Checkpoint

- **Phase:** Ready for v1.0.0 Release (all 6 roadmap milestones complete; M5 awaiting Draft PR merge)
- **Active Branch:** `feat/m5-verify-ci-release`
- **Next Eligible Milestone:** None (all milestones done)
- **Release Gate:** Merge M5 Draft PR into `main`, then tag `v1.0.0` to trigger 3-OS release build

## Environment Snapshot (Omarchy Linux)
- Installed: `rustc 1.100.1`, `cargo 1.100.1`, `clippy 0.1.100`, `node v26.13.1`, `pnpm 12.29.0`, `google-chrome-stable`, `pdftoppm`, `pdftotext`, `gh` (`matthewsardeng`)
- Shell PATH preflight: `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"`

## Milestone Queue (`docs/roadmap/state.json`)
- [x] M1: Toolchain, Workspace, Fault-Blame Brain & Hash-Chained SQLite Store (`ae10a77`, merged)
- [x] M2: Cross-Platform Unprivileged Prober & Frozen API Contracts (`1adeab3`, merged)
- [x] M3A: Consumer Accountability Suite, Axum API & `lineproofd` (`c5a1b31`, merged)
- [x] M3B: `sardine-design` Tactile Paper React UI (`59773d6`, merged)
- [x] M4: Integration, Embedded UI & Tauri v2 Desktop + Tray (`f808ea2`, merged)
- [x] M5: 3-OS CI Matrix, `sardine-verify` Proof & Release Polish (awaiting PR merge)

## Latest Verification (`./scripts/verify-lineproof.sh`)
- UI: `pnpm typecheck` exit 0, `pnpm test` 6 files / 17 passed, `pnpm build` exit 0
- Rust: `cargo test --workspace` 73 passed, 0 failed, 1 ignored; `cargo clippy --workspace --all-targets -- -D warnings` exit 0
- Daemon & CLI: 3 live probe ticks, intact `VALID`, 1-byte tamper `INVALID` (rc=1), 2 hop IPs redacted, zero external CDNs
- Browser UI: 5 screenshots (`1280x800` light/dark/forensic, `360x800` light/dark), zero overflow/gradients/console errors, WCAG Enter/Escape focus return
- A4 PDF: 1 clean unclipped page (`pdftotext` confirms `Billing Credit Request:` + `Integrity Proof:`, zero leaked IPs, sequential `1./2./3.` sections)
- Desktop binary: isolated `target/release/lineproof`, 1 live probe sample, clean SIGTERM exit (`rc=143`), ledger `VALID`
- Release prep: `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `README.md` (`check-prose.py` 0 errors, 0 warnings)

## Next Action
Review and merge M5 Draft PR, optionally update `Roadmap-2027/README.md` with user approval, and push tag `v1.0.0`.
