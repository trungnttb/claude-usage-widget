# CLAUDE.md

Read `AGENTS.md` first — it holds the project rules, the layout, and the
non-negotiables. This file adds only what is specific to Claude Code.

## Commands

```bash
npm run tauri dev       # run the app with hot reload
npm run tauri build     # produce installers
cargo check   --manifest-path src-tauri/Cargo.toml
cargo clippy  --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test    --manifest-path src-tauri/Cargo.toml
cargo fmt     --manifest-path src-tauri/Cargo.toml
```

The verification gate before marking any backlog item done: `cargo fmt --check`, `cargo check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test`. All four, actually
executed.

`--all-targets` is not decoration: without it clippy skips test code, and a
test-only mistake (a missing trait import) passed the gate once and only turned
up on the next run.

## The installer does not follow a debug build

`cargo test`, `cargo run` and `cargo build` all produce `target/debug/`. The
release binary and the installer only change when `npm run tauri build` runs.

This has already been got wrong once: two features were verified in a debug
build and reported as done while the installer on disk still predated them.
After changing anything a person installs rather than runs from the repo, run
the release build too, and check the timestamps rather than assuming:

```bash
# macOS — BSD ls has no --time-style, so use stat
stat -f '%Sm  %z bytes  %N' -t '%H:%M:%S' \
  src-tauri/target/release/bundle/dmg/*.dmg
# Windows / Linux
ls -la --time-style=+%H:%M:%S src-tauri/target/release/bundle/nsis/*.exe
```

What each platform actually produces:

- **macOS** builds only the `.dmg`, whatever `tauri.conf.json` lists. The `nsis`
  target is skipped silently, with no error. `bundle/macos/` is left **empty**:
  Tauri copies the `.app` into the `.dmg` and then deletes it (`Cleaning …` in
  the log), so the `.dmg` is the only artifact whose timestamp can be checked.
- **Windows** builds the NSIS installer. Cross-compiling either one is not
  possible, and `cargo check --target x86_64-pc-windows-msvc` does not work from
  macOS either: `tauri-winres` needs `llvm-rc`. To type-check a
  `#[cfg(windows)]` block from macOS, drop the gate, run clippy, put it back.
  Replacing the gate with `cfg(all())` does not work (clippy rejects it as
  `non_minimal_cfg`); delete the attribute line instead. This only helps for
  code built from cross-platform APIs: the overlay block in `window.rs` calls
  `set_overlay_icon`, which exists only on Windows and cannot compile here.

## Reading the user's own transcripts

This app parses `~/.claude/projects/**/*.jsonl` and `~/.codex/sessions/**/*.jsonl`
— the same files that hold this user's conversations. When developing, prefer
the fixtures in `src-tauri/tests/fixtures/` over the live directories. If a task
genuinely needs live data:

- Claude: read only the `usage`, `model`, `timestamp`, `requestId`, `cwd`, and
  `sessionId` fields; never read or quote `message.content`.
- Codex: read only `timestamp`, `type`, `payload.type`, `payload.info`,
  `payload.rate_limits`, and `session_meta` / `turn_context` ids, `cwd` and
  `model`. Never read `response_item` payloads, and never open
  `~/.codex/auth.json`.

Running the app against real data rewrites real state: the first launch copies
the old `claude-usage-widget/` settings and removes the old "Claude Usage" login
item. To look at the UI without that, run the debug binary with `HOME` pointed
at a scratch directory that symlinks `.claude/projects` and `.codex/sessions`.

## Do not run the app to "check usage"

`claude -p "/usage"` is the app's data source, not a debugging shortcut. Each
call spawns a full CLI (~2.9s). Use the fixture in
`src-tauri/tests/fixtures/usage-output.txt` when working on the parser.

## Scope

Anything touching authentication, credentials, or outbound network calls is out
of scope by default — see `AGENTS.md` non-negotiables 1 and 2. Raise it with the
user rather than implementing it.
