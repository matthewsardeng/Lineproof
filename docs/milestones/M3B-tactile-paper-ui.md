# M3B: `sardine-design` Tactile Paper React UI (Calm + Forensic + Sheets)

## Kickoff Header
- **Locked Project Root:** `/home/matt/Documents/Work/Lineproof`
- **Model Tier:** `visual-fast` *(hint: `Helium (High)`)*
- **Branch:** `feat/m3b-tactile-paper-ui` (from updated `main` after M2 merge)
- **Parallel Safety:** `Parallel-Safe with M3A (track=ui; use git worktree ../Lineproof-wt-m3b when running alongside M3A)`
- **Active Skills:** `sardine-mode`, `sardine-design`, `sardine-review`, `sardine-github`
- **Shell PATH Preflight:** `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"`

## Read First
- `.antigravity/state.md`
- `AGENTS.md`
- `docs/PLAN.md` (section 3)
- `docs/contracts/api-v1.json`
- `ui/src/types/api.ts`
- `/home/matt/.gemini/config/skills/sardine-design/SKILL.md`
- `/home/matt/.gemini/config/skills/sardine-design/references/tactile-paper-tokens.css`

## Goal & Observable Outcome
Build the entire human-centered React + TypeScript + Tailwind frontend in `ui/` using `sardine-design`'s reversible Tactile Paper Light & Dark token system. Ship the Calm default view (`FaultChain`, `ActivityReadiness`, `Seismograph`, 1-click `LagMarkerSheet`, `DossierSheet` with ticket script / bill proration / redaction) plus the progressive-disclosure `ForensicPanel` and Local/Remote ThinkPad Node Switcher, cleanly wired to a typed `LineproofClient` interface with HTTP/SSE + fixture mock support and Vitest behavioral tests.

## Files Owned (Scope Boundary)
- Create:
  - `package.json` (root workspace scripts for `ui/` only; leave `tauri` scripts ready for M4)
  - `ui/package.json`, `ui/tsconfig.json`, `ui/vite.config.ts`, `ui/index.html`
  - `ui/src/styles/tokens.css` (exact `sardine-design` Tactile Paper Light + Dark tokens + WCAG-verified `--warn`)
  - `ui/src/lib/client.ts` (`LineproofClient` interface + HTTP/SSE implementation + deterministic fixture mode for standalone dev/testing)
  - `ui/src/components/FaultChain.tsx` (5-node strip: `Your Device` -> `Router` -> `ISP Line` -> `Internet` -> `DNS` + plain-English Verdict Banner)
  - `ui/src/components/ActivityReadiness.tsx` (4 tiles: `Video Calls`, `Gaming`, `Streaming`, `Browsing`)
  - `ui/src/components/Seismograph.tsx` (explicit-height `CLS = 0` SVG/Canvas timeline with outage bands and clickable lag-moment pins)
  - `ui/src/components/LagMarkerSheet.tsx` (native `<dialog>` with tags, optional note, focus restoration)
  - `ui/src/components/DossierSheet.tsx` (window picker, 1-click Privacy Redaction toggle, bill proration inputs, flat `--stage` charcoal ticket-script block, A4 PDF/JSON/CSV download buttons)
  - `ui/src/components/ForensicPanel.tsx` (`p50/p95/p99` percentiles, ISP vs Direct DNS diff, incident table, SHA-256 chain badge, Local vs Remote ThinkPad Node Switcher)
  - `ui/src/App.tsx`, `ui/src/main.tsx`
  - `ui/src/__tests__/*.test.tsx` (Vitest + Testing Library behavioral & keyboard tests)
- Do NOT touch: `crates/**`, `src-tauri/**`, `deploy/**`, `docs/contracts/api-v1.json`.

## Frozen Contracts to Respect
- Import all API types strictly from `ui/src/types/api.ts` (never invent undocumented fields).
- `sardine-design` non-negotiables:
  - Zero `linear-gradient` / `radial-gradient` / `conic-gradient` / glow orbs / fake macOS traffic-light dots / ALL-CAPS micro-labels / card-in-card nesting / emoji-as-icons.
  - Never convey status by color alone (always pair icon + text label + metric).
  - WCAG 2.2 AA: `44px` touch targets, `>= 4.5:1` body contrast, `2px solid var(--focus-ring)` `:focus-visible`, full `Tab`/`Enter`/`Escape` keyboard flow with focus return on `<dialog>` close, `tabular-nums`, composite-only transitions (`transform`/`opacity`), `@media (prefers-reduced-motion: reduce)`, zero horizontal overflow at `360px` and `1280px`.

## Vertical-Slice TDD Steps
1. Scaffold `ui/` (Vite + React + TypeScript + Tailwind + Vitest + `@testing-library/react`) with zero external font CDNs and no-flash Light/Dark theme init.
2. Implement `ui/src/styles/tokens.css` from `sardine-design` `tactile-paper-tokens.css`.
3. Write failing behavioral tests for `FaultChain` (renders all 5 nodes, identifies `isp_access` fault with plain-English copy and non-color indicators), `ActivityReadiness` (renders grades & reasons), `LagMarkerSheet` (opens, submits tag/note, closes on Escape and restores focus), and `DossierSheet` (toggles redaction, computes/displays proration & ticket script). Implement components to green.
4. Implement `Seismograph`, `ForensicPanel` (including Node Switcher persistence in `localStorage`), and responsive `App.tsx` (`Calm` / `Forensic` toggle + Light/Dark toggle).
5. Run `pnpm typecheck && pnpm test && pnpm build` and verify zero bundle warnings or anti-slop violations.

## Overlooked-Bug & Edge-Case Sweep (Mandatory Before Proof Gate)
- Audit for EventSource/SSE reconnection leaks on unmount, theme flash on first paint, `<dialog>` focus-trap/Escape focus-return bugs, mobile `360px` horizontal overflow, empty/offline state rendering, and `CLS` shifts in `Seismograph`.

## Verification Commands (Must Run Fresh After Final Edit)
```bash
(cd /home/matt/Documents/Work/Lineproof/ui && pnpm typecheck && pnpm test && pnpm build)
```

## Context-Weight Circuit Breaker
- If this session exceeds ~25-30 turns or hits Strike-2 on the same assumption: STOP, rewrite `.antigravity/state.md` (`<= 35` lines), commit WIP on `feat/m3b-tactile-paper-ui`, and hand off to a fresh chat.

## Exit Gate
1. Overlooked-Bug Sweep completed; `pnpm typecheck`, `pnpm test`, and `pnpm build` pass fresh after final edit.
2. Run `sardine-review` anti-slop & security preflight (zero hardcoded colors outside `tokens.css`, zero gradients, zero `U+2014` em dashes).
3. Update ONLY `M3B` to `"status": "done"` in `docs/roadmap/state.json`, check off `M3B` in `docs/PLAN.md`, rewrite `.antigravity/state.md` (`<= 35` lines), and run `validate-roadmap.py`.
4. Push `feat/m3b-tactile-paper-ui` and open a Draft PR (`gh pr create --draft`) with `## Summary` and exact `## Verification` output.
5. STOP strictly after M3B and return a `<= 15`-line summary (what passed, Draft PR URL, next milestone).
