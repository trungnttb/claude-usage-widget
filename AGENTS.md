# AGENTS.md

Instructions for any AI agent working in this repository. Agent-agnostic; see
`CLAUDE.md` for Claude Code specifics.

## What this project is

A desktop widget + tray indicators showing coding-agent usage side by side —
Claude Code and Codex: how much of each subscription rate limit is spent, the
token traffic, and for Claude what it would cost at API rates. Tauri v2 (Rust
backend, HTML/CSS/JS frontend). Targets Windows and macOS. Formerly "Claude
Usage"; see `docs/decisions/0005-nhieu-provider.md`.

## Non-negotiables

1. **Never read `~/.claude/.credentials.json` or `~/.codex/auth.json`.** Both
   hold account tokens with full scope. Claude's rate-limit percentages come
   from spawning `claude -p "/usage"`; Codex's from the `rate_limits` block it
   writes into its own session files. Never from calling endpoints with a
   token. See `docs/decisions/0003-khong-doc-credentials.md` and `0005`.
2. **Never transmit usage data anywhere.** Everything stays on the machine. The
   app makes no outbound network requests. If a task seems to need one, stop and
   ask.
3. **Deduplicate transcript records.** Claude: one API response writes several
   JSONL lines carrying the same `usage` block. Key on `message.id` +
   `requestId`. Measured on real data: 48.9% of usage blocks are duplicates.
   Skipping this roughly doubles every reported number. Codex: count
   `last_token_usage` of a `token_count` event only when the thread's running
   total changed; key on thread id + running total.
4. **Price cache tiers separately.** `cache_read` is ~99% of input volume and is
   billed at a fraction of the input rate. Summing raw input tokens is wrong by
   orders of magnitude.

## Language

- **Code, comments, identifiers, commit messages, log strings: English.**
- **`README.md` and everything in `docs/`: Vietnamese.**
- `AGENTS.md` and `CLAUDE.md` stay English — they are read by tools.

## Comments

Comments record constraints the code cannot state itself: an upstream format
quirk, a platform limitation, a unit. Never narrate history ("fixed review
finding", "refactored"). That is reviewer conversation and becomes noise on
merge.

## Line endings

LF everywhere, enforced by `.gitattributes` (`* text=auto eol=lf`). The repo
used to be mixed, and it cost a whole-file diff: a tool that reads a CRLF file
and writes it back as LF rewrites every line, and the real change disappears
into 2000 rewritten lines. Editing scripts must write bytes back in the encoding
they read — check `git diff --stat` before believing a diff.

## Evidence discipline

Do not report a task green without running it. `cargo check`, `cargo clippy`,
and `cargo test` are the gates. When reporting, separate "ran it and observed X"
from "inferred X from reading the code". If a test fails, say so and paste the
output.

## Layout

```
src/                  frontend: HTML/CSS/JS, no build step, no framework
  widget.*            the floating window
  settings.*          the settings window
src-tauri/src/
  lib.rs              commands, the two polling loops, app setup
  snapshot.rs         the single struct the frontend renders, one entry per provider
  collector.rs        runs every source, assembles the snapshot
  provider.rs         provider ids, names, tags, whether a provider is priced
  pricing.rs          model price table + cost math (Claude only)
  tail.rs             incremental reads of append-only JSONL directories
  transcript.rs       Claude transcript parsing and dedup
  codex.rs            Codex rollout parsing, dedup, and its rate-limit block
  aggregate.rs        per-day / model / project / session totals
  usage_cli.rs        spawns `claude -p "/usage"`, parses it, holds the result
  usage_reset.rs      reset date/time formats and explicit timezones
  forecast.rs         projects the burn rate to the end of a window
  alerts.rs           decides when a limit is worth interrupting for, per provider
  settings.rs         persisted user settings
  window.rs           widget placement, position memory, taskbar indicator
  tray.rs             one tray icon per chosen provider, its menu, its number
  tray_icon.rs        bitmap font and badge rasterizer
tools/                one-off generators run by hand, not part of the build
docs/                 Vietnamese; backlog.md is the work queue
docs/decisions/       ADRs; add one when a choice constrains later work
```

Two rules the layout encodes. The frontend computes nothing: it renders
`Snapshot` and nothing else, so a figure that looks wrong is a backend bug.
And `pricing.rs` knows nothing about files, so the price table can change
without touching how transcripts are read.

`src-tauri/icons/` is generated from `src-tauri/icon-source.png` by
`node tools/make-icon.mjs && npx tauri icon src-tauri/icon-source.png`. Edit the
generator, never the generated files.

## Working the backlog

`docs/backlog.md` is the queue. Each item has an ID (`CUW-nnn`), acceptance
criteria, and dependencies. Take items in dependency order. When an item is
done, set its status to `done` in that file in the same change that implements
it — a backlog that disagrees with the code is worse than no backlog.

Do not start an item whose dependencies are not `done`.

## Platform facts already verified

Do not re-research these; they were checked against the live API docs and the
machine.

- `TrayIcon::set_title` works on macOS and Linux, **not Windows**. Showing a
  number in the Windows tray means rendering it into the 32x32 icon.
- Doing both — rasterizing the number into the icon *and* calling `set_title` —
  shows it twice on macOS: once in the level colour, once in the menu bar's own.
  The bitmap is there for Windows only, so `tray.rs` skips it on macOS.
- `src-tauri/icons/32x32.png` is a filled rounded square: 74% of its pixels are
  fully opaque, 16% transparent. `icon_as_template(true)` renders by alpha, so
  it would draw as a solid black tile. A monochrome menu bar icon needs its own
  asset, not this one.
- `TrayIcon::set_tooltip` works on Windows and macOS, not Linux.
- `WebviewWindow::set_progress_bar` drives the Windows taskbar button and the
  macOS Dock; on Linux it needs libunity. The app uses
  `ActivationPolicy::Accessory` on macOS to hide from the Dock while keeping
  widget and settings windows activatable. Usage stays in the widget and menu
  bar; opening settings and quitting remain available from the menu bar.
- `set_badge_count` is unsupported on Windows — use `set_overlay_icon`.
- `set_skip_taskbar` is unsupported on macOS.
- `claude -p "/usage" --output-format json` returns the limit text in `.result`,
  costs no tokens (`total_cost_usd: 0`, `num_turns: 0`), and takes ~2.9s.
- A bundled macOS app is launched with `/` as its working directory, and a child
  process inherits it. The CLI takes its working directory to be the project it
  is looking at, so from `/` it reads into every protected folder in the home
  directory, and macOS asks the user to allow Desktop, Music, Documents and the
  rest **in the app's name**. `usage_cli.rs` therefore runs the command in an
  empty directory of its own. Measured on this machine: five polls, every
  session file carrying `"cwd":"/"`.
- Codex (`codex-cli 0.172.0`, measured 2026-12-03 on 169 files): one
  `rollout-*.jsonl` per thread under `$CODEX_HOME/sessions/YYYY/MM/DD/`, first
  line always `session_meta`. `token_count` events carry `rate_limits.primary`
  / `secondary` with `used_percent`, `window_minutes`, `resets_at`. Windows seen:
  `[300, 10080]` and `[10080, null]` — the weekly window can sit in `primary`,
  so assign by length. `input_tokens` includes `cached_input_tokens`;
  `output_tokens` includes reasoning. 19 events carry only `total_tokens`.
  Summing counted events reproduces each file's final running total exactly
  (85,090,378 tokens across all files, checked independently with `jq`).
- Every `/usage` poll leaves a session transcript in
  `~/.claude/projects/<cwd slug>/`, ~2.4 KB each, one file per poll. They carry
  no `usage` block, so they do not affect the figures — but they accumulate
  inside the directory the transcript scanner walks.
