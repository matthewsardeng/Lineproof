# M2: Cross-Platform Unprivileged Prober & Frozen API Contracts

## Kickoff Header
- **Locked Project Root:** `/home/matt/Documents/Work/Lineproof`
- **Model Tier:** `planner-executor` *(hint: `Orchestrator (Neon High planner + Helium High executor)`)*
- **Branch:** `feat/m2-prober-and-contracts` (from updated `main` after M1 merge)
- **Parallel Safety:** `Sequential (Phase A Contract Freeze)`
- **Active Skills:** `sardine-mode`, `sardine-review`, `sardine-github`
- **Shell PATH Preflight:** `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"`

## Read First
- `.antigravity/state.md`
- `AGENTS.md`
- `docs/PLAN.md` (sections: 2, 3, 4)

## Goal & Observable Outcome
Implement the unprivileged 5-layer network topology discovery and concurrent probing engine across Linux, macOS, and Windows (no root/admin required), prove it works against both trait-injected mocks and the live Linux network, and freeze the exact JSON/SSE API DTOs + TypeScript contract file so `M3A` (Backend/CLI) and `M3B` (UI) can execute in parallel with zero drift.

## Files Owned (Scope Boundary)
- Create:
  - `crates/lineproof-core/src/platform/mod.rs`
  - `crates/lineproof-core/src/platform/linux.rs`
  - `crates/lineproof-core/src/platform/macos.rs`
  - `crates/lineproof-core/src/platform/windows.rs`
  - `crates/lineproof-core/src/probe.rs`
  - `crates/lineproof-core/src/contracts.rs` (request/response DTOs for every `/api/*` endpoint)
  - `docs/contracts/api-v1.json` (canonical fixture + schema examples for all endpoints)
  - `ui/src/types/api.ts` (frozen TypeScript mirror of `contracts.rs`)
- Modify:
  - `crates/lineproof-core/src/lib.rs`
  - `crates/lineproof-core/Cargo.toml` (only if minimal networking crate needed)
- Do NOT touch: `crates/lineproofd/**` (beyond keeping workspace green), `src-tauri/**`, React UI components.

## Frozen Contracts to Respect
- Unprivileged only: zero raw ICMP sockets requiring root/UAC. Use TCP connect/RST timing, unprivileged OS route/DNS/traceroute inspection, and UDP/TCP DNS queries.
- Anycast consensus targets: `1.1.1.1:443`, `8.8.8.8:443`, `9.9.9.9:443` (require >= 2 degraded targets before flagging upstream).
- Every endpoint DTO in `contracts.rs` must serialize identically to `docs/contracts/api-v1.json` and match `ui/src/types/api.ts`.

## Vertical-Slice TDD Steps
1. Define `PlatformNetwork` and `ProbeTransport` traits for deterministic fault injection.
2. Write failing parser unit tests for Linux (`/proc/net/route`, `/etc/resolv.conf`, `traceroute -n`), macOS (`route -n get default`, `scutil --dns`), and Windows (`route print` / `tracert -d`) outputs, including malformed/offline edge cases. Implement all 3 OS adapters to green.
3. Write failing behavioral tests in `probe.rs` covering: concurrent 5-layer tick execution, automatic ISP Hop-2 re-discovery when default gateway changes, rolling jitter calculation, and feeding ticks cleanly into `blame.rs` + `store.rs`. Implement `probe.rs` to green.
4. Implement `contracts.rs`, emit/test JSON round-trips against `docs/contracts/api-v1.json`, and write `ui/src/types/api.ts`.
5. Run one live non-root smoke test on this Linux host verifying real gateway, anycast RTT, and dual DNS latency without errors.

## Overlooked-Bug & Edge-Case Sweep (Mandatory Before Proof Gate)
- Audit for zombie subprocesses (`traceroute`/`tracert` timeouts), unclosed TCP/UDP sockets, async cancellation races, IPv6/dual-stack route parsing quirks, offline/VPN gateway changes, and Rust-to-TypeScript DTO schema drift.

## Verification Commands (Must Run Fresh After Final Edit)
```bash
(cd /home/matt/Documents/Work/Lineproof && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings)
```

## Context-Weight Circuit Breaker
- If this session exceeds ~25-30 turns or hits Strike-2 on the same assumption: STOP, rewrite `.antigravity/state.md` (`<= 35` lines), commit WIP on `feat/m2-prober-and-contracts`, and hand off to a fresh chat.

## Exit Gate
1. Overlooked-Bug Sweep completed; `cargo test --workspace`, `cargo clippy`, and live Linux unprivileged probe smoke test pass fresh after final edit.
2. `contracts.rs`, `docs/contracts/api-v1.json`, and `ui/src/types/api.ts` are strictly aligned and frozen.
3. Update ONLY `M2` to `"status": "done"` in `docs/roadmap/state.json`, check off `M2` in `docs/PLAN.md`, rewrite `.antigravity/state.md` (`<= 35` lines) noting `M3A` and `M3B` are unlocked in parallel, and run `validate-roadmap.py`.
4. Push `feat/m2-prober-and-contracts` and open a Draft PR (`gh pr create --draft`) with `## Summary` and exact `## Verification` output.
5. STOP strictly after M2 and return a `<= 15`-line summary (what passed, Draft PR URL, next parallel milestones `M3A || M3B`).
