# M1: Toolchain, Workspace, Fault-Blame Brain & Hash-Chained SQLite Store

## Kickoff Header
- **Locked Project Root:** `/home/matt/Documents/Work/Lineproof`
- **Model Tier:** `planner-executor` *(hint: `Orchestrator (Neon High planner + Helium High executor)`)*
- **Branch:** `feat/m1-core-brain` (from `main`)
- **Parallel Safety:** `Sequential (Phase A Foundation)`
- **Active Skills:** `sardine-mode`, `sardine-review`, `sardine-github`
- **Shell PATH Preflight:** `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"`

## Read First
- `.antigravity/state.md`
- `AGENTS.md`
- `docs/PLAN.md` (sections: 1, 2, 3)

## Goal & Observable Outcome
Install the Rust toolchain on Omarchy Linux if missing, scaffold the Cargo workspace (`crates/lineproof-core` and stub `crates/lineproofd`), and ship the fully unit-tested core domain brain: deterministic 5-layer Fault-Blame attribution (`FaultDomain`), 4-activity readiness grading (`ActivityReadiness`), incident coalescing, and bundled SQLite WAL persistence with an append-only SHA-256 hash chain that rejects tampered rows.

## Files Owned (Scope Boundary)
- Create:
  - `Cargo.toml`
  - `crates/lineproof-core/Cargo.toml`
  - `crates/lineproof-core/src/lib.rs`
  - `crates/lineproof-core/src/model.rs`
  - `crates/lineproof-core/src/blame.rs`
  - `crates/lineproof-core/src/store.rs`
  - `crates/lineproofd/Cargo.toml`
  - `crates/lineproofd/src/main.rs` (minimal placeholder so workspace builds cleanly)
- Do NOT touch: `ui/**`, `src-tauri/**`, `deploy/**`.

## Frozen Contracts to Respect
- Implement exact enum names (`FaultDomain`, `ReadinessGrade`, `LinkType`, `MomentTag`) and SQLite WAL tables (`probe_samples`, `incidents`, `user_moments`, `hash_ledger`) from `docs/PLAN.md` Section 3.
- Hash chain invariant: `entry_hash = SHA256(prev_hash || canonical_json(record))` with genesis `prev_hash = "0".repeat(64)`.

## Vertical-Slice TDD Steps
1. Verify/install Rust (`rustup` / `cargo` via `pacman -S --needed rustup` + `rustup default stable` if absent) and confirm `rustc --version` and `cargo --version`.
2. Scaffold Cargo workspace (`crates/lineproof-core`, `crates/lineproofd`) with `rusqlite` (`bundled`), `serde`, `serde_json`, `sha2`, `chrono`, `thiserror`, `tokio`.
3. Write failing tests in `blame.rs` covering all 7 `FaultDomain` classifications (healthy, local link down, router spike/loss, ISP hop-2 loss with healthy router, upstream anycast consensus >= 2 targets failing, ISP DNS stall vs healthy direct DNS, total offline) plus all 4 `ActivityReadiness` grades (`VideoCalls`, `Gaming`, `Streaming`, `Browsing`). Implement `model.rs` and `blame.rs` to green.
4. Write failing tests in `store.rs` covering WAL mode, 90-day retention pruning, incident start/coalesce/close lifecycle, user lag moment bookmarking, and SHA-256 ledger verification (valid chain passes; mutating 1 byte in `payload_json` fails with exact broken `seq`). Implement `store.rs` to green.

## Overlooked-Bug & Edge-Case Sweep (Mandatory Before Proof Gate)
- Audit for SQLite WAL lock contention, clock-skew or out-of-order timestamps in incident coalescing, canonical JSON serialization stability in SHA-256 hashing, NaN/Inf RTT edge cases, and integer overflow on durations.

## Verification Commands (Must Run Fresh After Final Edit)
```bash
(cd /home/matt/Documents/Work/Lineproof && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings)
```

## Context-Weight Circuit Breaker
- If this session exceeds ~25-30 turns or hits Strike-2 on the same assumption: STOP, rewrite `.antigravity/state.md` (`<= 35` lines), commit WIP on `feat/m1-core-brain`, and hand off to a fresh chat.

## Exit Gate
1. Overlooked-Bug Sweep completed; `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass fresh after final edit.
2. Run `sardine-review` security/deslop preflight (formal comments only, zero untracked temp artifacts).
3. Update ONLY `M1` to `"status": "done"` in `docs/roadmap/state.json` (with `completed_at`, `commit`, `verification_note`), check off `M1` in `docs/PLAN.md`, rewrite `.antigravity/state.md` (`<= 35` lines), and run `validate-roadmap.py`.
4. Push `feat/m1-core-brain` and open a Draft PR (`gh pr create --draft`) with `## Summary` and exact `## Verification` output.
5. STOP strictly after M1 and return a `<= 15`-line summary (what passed, Draft PR URL, next milestone `M2`).
