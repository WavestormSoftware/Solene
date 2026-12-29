# Solene

A Rust web browser: Rune UI, Ladybird engine, Linux first. `plan.md` holds the decisions, architecture and phase gates. `docs/STATUS.md` holds the current state. Read both before you start.

## Rules

- Work on one phase at a time. Stop at its gate and report. Never start the next phase yourself. The one exception is phase 1 during phase 0, see `plan.md` section 8.
- Use only source references the lead gives you. Don't copy code from any other project without asking.
- Never compile Ladybird on this machine without asking. Use `cargo xtask engine fetch`.
- Read the real header or crate source before you use an API. Quote the file and line in your notes. If you can't find it, say so instead of guessing.
- Ladybird patches live in `engine/patches/`, one feature per file, applied in name order. Prefer a host-side solution; patch only what LibWebView can't do. CI builds them.
- `unsafe` only in `crates/solene-engine` and platform code. Each block gets a `// SAFETY:` comment.
- Commit in small logical steps. Don't push unless asked.

## Work as a team

You are the lead. You own the plan, the interfaces, the commits and the final checks. Hand off work when it saves time or keeps this session's context small.

| Agent | Use for |
|---|---|
| `scout` | Any question that takes more than two or three file reads. Start several at once for separate questions. |
| `builder` | A task with clear files, a fixed interface and its own test. |
| `reviewer` | Every diff in `bridge/`, `crates/solene-engine` or `unsafe` code, before you commit it. |

How to split work:

1. Settle shared types and function signatures yourself first, and commit them. Builders code against those.
2. Give each builder its own files. Two agents never edit the same file at the same time.
3. Run at most three builders at once. They share one build folder, so more of them mostly wait for each other.
4. Each handoff contains: the goal, the files it may change, the signatures to use, the facts scouts found, and the check that proves it works. Subagents start without your context.
5. Keep working on something else while they run. Never redo a task you handed off.
6. Read the diff yourself, run the full check once for the batch, then commit.

Do it yourself when the task is small, touches one file, or needs back-and-forth debugging. Explaining it would take longer than doing it.

## Two agent setups, one source

`.opencode/` and `opencode.json` are the source. `.claude/skills` is a symlink. `.claude/agents/` and `.mcp.json` are generated: after a change, run `cargo xtask agents`. `cargo xtask check` fails when they differ.

## Save time

- Check one crate while you work: `cargo check -p <crate>`. Run `cargo xtask check` once, before a commit.
- Build the UI against the mock engine. Load the real engine only for engine work.
- Never wait idle for CI. Continue with other work in the phase and look again later.
- Search with `rg` and read the lines you need, not whole files. Show only the relevant part of long command output.
- Save facts that scouts find in `docs/api-notes.md` with file, line and commit, so nobody looks them up twice.
- Speed never replaces a check. Skipping one usually costs more time later.

## Before you call something done

1. `cargo xtask check` passes.
2. UI change: use the `solene-ui-check` skill and look at the images.
3. Engine or bridge change: use the `solene-engine` skill and load a real page.
4. `docs/STATUS.md` says what works, what doesn't and what you measured.

Report a failing check as failing. Never weaken or delete a test to make it pass. If a gate fails twice for the same reason, stop and explain the options.

## Long sessions

Write findings to `docs/STATUS.md` as you go, not only in chat. Start a new session for each phase.
