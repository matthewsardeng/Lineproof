# Lineproof Universal Loop Prompt

Paste the exact prompt block below on loop across fresh sessions. Do not edit it between milestones: it automatically picks the next eligible `"in_progress"` or `"pending"` milestone from `docs/roadmap/state.json`, executes strictly ONE milestone, opens a Draft PR, and stops with a `<= 15`-line summary.

## Workspace Handoff Flow
1. **First run (optional right after planning) -> Best practice:** Open `/home/matt/Documents/Work/Lineproof` as its own **separate project** in your sidebar (all global `sardine-*` skills inherit automatically), start a fresh chat on the milestone's recommended model, and paste the prompt below.
2. **Parallel Phase B (`M3A` and `M3B` after `M2` is merged):** Run one chat with `track=core` appended (in `/home/matt/Documents/Work/Lineproof`, `Orchestrator (Neon)`) and a second chat with `track=ui` appended (in `git worktree` `/home/matt/Documents/Work/Lineproof-wt-m3b`, `Helium (High)`).

---

## Copy-Paste Loop Prompt

```text
Read `AGENTS.md`, `docs/roadmap/state.json`, and `.antigravity/state.md`. Follow `sardine-mode` (plus any phase skill listed in the selected milestone card).
Active Project: `/home/matt/Documents/Work/Lineproof` (prepend `$HOME/.cargo/bin:$HOME/.local/share/mise/shims` to PATH when running shell commands).

Execute STRICTLY ONE milestone in this session:
1. Inspect `docs/roadmap/state.json` and select the FIRST milestone whose `status` is `"in_progress"` or `"pending"` AND whose `depends_on` milestones are all `"done"` (if `track=<name>` is appended below, filter to that track). If all milestones are `"done"`, report DONE and stop. If the next milestone is blocked on an unmerged dependency PR, report the blocker and stop.
2. Read the selected milestone's card (`card` path in `state.json`) and any frozen contract files it lists. Ensure you are on the card's dedicated feature branch from updated `main` (never push directly to `main`; use a separate git worktree when running a parallel track).
3. Strictly respect the milestone's `files_owned` boundary. Do NOT modify files owned by another track or out-of-scope module.
4. Implement the selected milestone cleanly using vertical-slice TDD (`sardine-mode`). Permit only formal open-source comments (zero narration slop, zero dead code, zero `U+2014` em dashes in docs/prose).
5. Respect the Context-Weight Circuit Breaker: if this session exceeds ~25-30 turns or hits Strike-2 on the same assumption, STOP, leave `"status": "in_progress"` in `docs/roadmap/state.json`, rewrite `.antigravity/state.md` (`<= 35` lines), commit WIP locally on the feature branch, and hand off to a fresh chat.
6. Before marking done, perform an explicit Overlooked-Bug & Edge-Case Sweep (async races, socket/handle/memory leaks, offline/timeout/permission errors, cross-OS path quirks, security/auth gaps, performance regressions), then run the card's exact Proof Gate fresh after the final edit plus `sardine-review` security/deslop preflight and `python3 ~/.gemini/config/skills/sardine-launch/scripts/validate-roadmap.py /home/matt/Documents/Work/Lineproof`.
7. Update ONLY this milestone in `docs/roadmap/state.json` (`status: "done"`, `completed_at`, `commit`, `verification_note`), check it off in `docs/PLAN.md`, and rewrite `.antigravity/state.md` (`<= 35` lines).
8. Commit atomically on the feature branch (Conventional Commit, zero AI trailers), push the branch, and open a Draft PR (`gh pr create --draft`) with `## Summary` and exact `## Verification` output.
9. STOP strictly after this single milestone and return a <= 15-line summary: what passed, Draft PR URL, and the next eligible milestone + recommended model.
```
