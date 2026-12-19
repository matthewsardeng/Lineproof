# M5: 3-OS CI Matrix, `sardine-verify` Real-Artifact Proof & Release Polish

## Kickoff Header
- **Locked Project Root:** `/home/matt/Documents/Work/Lineproof`
- **Model Tier:** `planner-executor` *(hint: `Orchestrator (Neon High planner + Helium Medium executor)`)*
- **Branch:** `feat/m5-verify-ci-release` (from updated `main` after M4 merge)
- **Parallel Safety:** `Release Gate (Sequential)`
- **Active Skills:** `sardine-mode`, `sardine-verify`, `sardine-review`, `sardine-readme`, `sardine-github`
- **Shell PATH Preflight:** `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"`

## Read First
- `.antigravity/state.md`
- `AGENTS.md`
- `docs/PLAN.md`
- `/home/matt/.gemini/config/skills/sardine-verify/SKILL.md`
- `/home/matt/.gemini/config/skills/sardine-readme/SKILL.md`

## Goal & Observable Outcome
Prove Lineproof end-to-end against every real compiled artifact (`lineproofd`, embedded web dashboard at `1280x800` & `360px`, printed A4 PDF Dossier, and Linux Tauri desktop binary), ship the 3-OS GitHub Actions release matrix (Windows `.msi`, macOS `.dmg`, Linux `.deb`/`.AppImage` + `lineproofd` binaries), run a full security/deslop audit, and publish a clear, layman-first `README.md` ready for `v1.0.0`.

## Files Owned (Scope Boundary)
- Create:
  - `.github/workflows/ci.yml` (test + clippy + UI typecheck/test on Linux, macOS, Windows)
  - `.github/workflows/release.yml` (tag-triggered `v*` 3-OS release build for desktop installers + `lineproofd` + SHA256SUMS)
  - `README.md` (following `sardine-readme`: layman-first, clear install/usage for Desktop + 24/7 ThinkPad Server, verified screenshots, zero AI slop, zero em dashes)
  - `scripts/verify-lineproof.sh` (deterministic repeatable verification lever)
- Modify:
  - `docs/PLAN.md` (check off M5)
  - `/home/matt/Documents/Work/Roadmap-2027/README.md` (mark Project #1 Lineproof status & repo link once shipped, only with user approval)

## Frozen Contracts to Respect
- Strict `sardine-verify` verdicts (`VERIFIED | NOT VERIFIED | INCONCLUSIVE`): never claim visual, PDF, or binary checks passed without executing against the real built artifacts and inspecting real output images.
- Zero `U+2014` em dashes in `README.md`, CI descriptions, commits, or PR body.

## Verification Steps (`sardine-verify` Real-Artifact Proof)
1. **Live Headless Daemon Proof:** Run `target/release/lineproofd run --db /tmp/lineproof-verify.db` against the real network for 3 probe ticks; execute `lineproofd status`, `lineproofd mark --tag call_froze --note "verify test"`, and `lineproofd dossier --window 1h --redact --monthly-fee 1699 --currency PHP --out /tmp/lineproof-dossier.html`. Run `lineproofd verify` on the exported `.lineproof.json` (confirm `VALID`), flip 1 byte in a copy, and confirm `INVALID` with non-zero exit code.
2. **Real Browser UI Proof:** Open the live `lineproofd` embedded UI (`http://127.0.0.1:7420`) in headless Chromium at `1280x800` and `360x800` in both Light and Dark themes. Capture screenshots, inspect visually, and verify: zero console/page errors, zero horizontal overflow, WCAG 2.2 AA keyboard navigation (`Tab`, `Enter`, `Escape` focus return on `<dialog>` sheets), and zero decorative gradients/slop.
3. **Real A4 PDF Dossier Proof:** Render `/tmp/lineproof-dossier.html` to `/tmp/lineproof-dossier.pdf` via Chromium `--print-to-pdf`, convert pages to PNG (`pdftoppm`), and visually inspect every page for clean A4 margins, zero clipping, crisp SVG timeline, and complete privacy redaction (zero raw IPs/MACs visible).
4. **Native Desktop Binary Proof:** Launch the built Tauri v2 Linux binary, confirm live UI rendering and clean exit, and clean up `/tmp/lineproof-*` scratch files.
5. **Security & Deslop Gate (`sardine-review`):** Confirm zero secrets, zero untracked temp files, formal comments only, and clean `cargo test` + `cargo clippy` + `pnpm typecheck && pnpm test && pnpm build`.

## Overlooked-Bug & Edge-Case Sweep (Mandatory Before Proof Gate)
- Audit for leftover temp DB/PDF/screenshot files, cross-OS CI matrix path quoting bugs (Windows PowerShell vs Linux/macOS bash), real-artifact PDF clipping or unredacted hostnames, and broken links or em dashes in `README.md`.

## Verification Commands (Must Run Fresh After Final Edit)
```bash
(cd /home/matt/Documents/Work/Lineproof && ./scripts/verify-lineproof.sh)
```

## Context-Weight Circuit Breaker
- If this session exceeds ~25-30 turns or hits Strike-2 on the same assumption: STOP, rewrite `.antigravity/state.md` (`<= 35` lines), commit WIP on `feat/m5-verify-ci-release`, and hand off to a fresh chat.

## Exit Gate
1. Overlooked-Bug Sweep completed; `./scripts/verify-lineproof.sh` passes with `VERIFIED` status across daemon, UI, A4 PDF, and desktop binary.
2. `sardine-review` security/deslop gate passes with zero findings.
3. Update ONLY `M5` to `"status": "done"` in `docs/roadmap/state.json`, check off `M5` in `docs/PLAN.md`, rewrite `.antigravity/state.md` (`<= 35` lines) to `Ready for v1.0.0 Release`, and run `validate-roadmap.py`.
4. Push `feat/m5-verify-ci-release` and open a Draft PR (`gh pr create --draft`) with `## Summary` and full `## Verification` proof.
5. STOP strictly after M5 and return a `<= 15`-line summary with all verified artifacts and the Draft PR URL.
