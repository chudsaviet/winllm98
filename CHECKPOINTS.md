# CHECKPOINTS.md — resume point for agents

This file is the agent's **working memory**. It lets an agent with a small context
window (e.g. Qwen) stop at any moment and continue later without re-reading
everything. Keep it short: **the whole file must stay under ~150 lines.**

## How to resume (do this at the start of every session)

1. Read **this file** completely.
2. Read `AGENTS.md` sections "Hard rules" and "Encoding" only if you don't
   remember them (they are the same for every step).
3. Read **only the current step** of PLAN.md: `tools/plan_section.sh <N>`
   (also `tools/plan_section.sh design` for steps 6–8, `appendix` for imports).
   Do not read the whole PLAN.md.
4. Run `git status --short` and `git log --oneline | head -5`. Uncommitted
   changes or a `wip: BROKEN` commit mean the last session stopped mid-task:
   check them against "Current" before doing anything else.
5. Open only the files listed under "Next action" / "Files touched". Use
   `grep -n` and `sed -n 'A,Bp'` to read parts of large files.
6. Continue from **Next action**.

## When to write a checkpoint

- After each sub-task that compiles or passes a test (small, frequent saves).
- Before anything risky (big refactor, toolchain change).
- When your context is getting full: **checkpoint first, then stop** — the next
  session resumes from here.
- When a step is finished (then also tick PLAN.md and add its Progress log line).
- A checkpoint after real progress goes **in the same Git commit** as the code it
  describes (`stepN wip: ...`, or `stepN: ...` for a finished step) — see AGENTS.md "Git".

## How to write a checkpoint

- **Overwrite** the "Current" section — it describes *now*, not history.
- **Append** one line to "History" (newest at the bottom). When History has more
  than 15 lines, delete the oldest lines of already-finished steps.
- Put durable discoveries (things true for all later steps) in "Facts", one line
  each. Remove facts that turn out wrong.
- Write facts, not stories: file paths, function names, exact commands, exact
  error text (first relevant line only). No code blocks longer than 5 lines —
  the code is in the repo.
- Never mark something done that you did not run and see pass.

---

## Current

- **Step:** 0 — Toolchain, custom target, skeleton window, exe checker
- **Status:** in progress — `make`, `make test`, `make check` pass (5120-byte EXE, i486 soft-float target, runs under Wine)
- **Done in this step:** git, toolchain pin, target spec, skeleton crates (app/sys/main/res/ui_cell) compile on 2024 edition.
- **Next action:** ask the user to confirm `bash tools/setup.sh` printed "All set.", then finish the rest of `tools/plan_section.sh 0` (review its acceptance list against the current tree).
- **Files touched (this step):** crates/winllm98/src/*, build.rs, i486-win98-windows-gnu.json, Makefile, .cargo/config.toml
- **Last command results:** `make` OK; `make test` OK (lint: OK); `make check`: `check_exe: OK (5120 bytes, 21 imports)`.
- **Last commit:** see `git log -1`.
- **Blocked on:** —

## Facts

(Durable knowledge for later steps: pinned nightly, flags that worked, Win32
quirks found, size numbers. One line each.)

- Git: SHA-1 repo (re-created 2026-12-19; the earlier SHA-256 history and its hashes are gone), branch `main` tracking `origin` = git@github.com:chudsaviet/winllm98.git (agents commit only; the user pushes).
- Toolchain: pinned `nightly-2026-12-18` in `rust-toolchain.toml` (user chose pinned nightly over stable 2026-12-19: stable 1.100.1 lacks build-std/JSON targets and forbids `-sse2` on i686). `setup.sh` reads the pin from that file. Bump only with a PLAN.md note.
- EXE size: unwind tables must stay off (`requires-uwtable: false` + `-Cforce-unwind-tables=no`): GNU ld keeps every function `.eh_frame` refers to, so `--gc-sections` freed nothing (130 KB → 5 KB).
- CPU target (user decision 2026-12-19): minimum **i486 / 486SX**, no x87/MMX/SSE. Spec: `cpu=i486`, `features=-mmx,-sse,-sse2,+soft-float`, `rustc-abi=softfloat`, `max-atomic-width=32`. A future-incompat warning about `avx2` in core's portable-simd is harmless (dead, runtime-gated code).
- Minimum system (user decision 2026-12-19) = Win98 SE minimum + network: 486DX-66, 24 MB RAM, VGA 640×480×16 colors, Ethernet or dial-up PPP. Dial-up is assumed already connected (no dialing wait; connect timeout stays 5 s). Hence: 16-color fallback palette, progress-based cancellable send (AGENTS targets, PLAN design + net step).
- `documentation/win32` = shallow submodule of MicrosoftDocs/win32 (Win32 guides; see AGENTS.md). Init: `git submodule update --init --depth 1`.

## History

(One line per checkpoint: `YYYY-MM-DD step N: what was achieved | exe=<bytes or -> | <commit hash>`)
- 2026-12-19 step 0: skeleton builds and runs under Wine | exe=5120 | see git log
- 2026-12-19 step 0: retarget to i486 soft-float; check_exe.sh forbids x87/MMX/P5+ ops; make/test/check pass | exe=5120 | see git log

2026-12-19 step 0: git init + initial docs/tools commit | exe=- | 38fc923
2026-12-19 step 0: re-created repo as SHA-1 on top of GitHub main; WIP skeleton committed, build broken | exe=- | see git log
