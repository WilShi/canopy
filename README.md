# Canopy

**Talk to your Mac.** An open-source, Rust take on real-time computer use — the idea behind [OpenAI's Skydive](https://openai.com/index/meet-skydive/), rebuilt as one binary, a tiny command language, and an MCP server any agent can drive.

[![CI](https://github.com/WilShi/canopy/actions/workflows/ci.yml/badge.svg)](https://github.com/WilShi/canopy/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.78%2B-orange.svg)](Cargo.toml)

**Screenshot → plan → act → screenshot**, in a loop. Simple commands never touch a model. Risky actions go through a deterministic gate. Everything streams, so the first click fires while the model is still writing the second command.

<sub>English · [简体中文](README.zh-CN.md)</sub>

```text
$ canopy run "find the 3rd image in the gallery and download it"

canopy · model gpt-5.2 · policy review · max steps 12
goal: find the 3rd image in the gallery and download it
step 1/12
  observe 1440x936 in 321 ms · app Safari · changed=false
  > scroll down 6
  ok scroll down 6  (9 ms, scrolled down 6)
  > click 512 318
  ok click 512 318  (14 ms, clicked 512,318)
  ...
✓ downloaded the 3rd image
```

---

## Why another one?

Skydive's speed comes from OpenAI's private stack: a live video feed of the desktop plus microphone audio going straight into a model. You cannot buy that channel through a public API — the open-source clones that appeared in the 48 hours after launch all came to the same conclusion and built the same thing instead:

- look on demand (one screenshot per model round),
- **answer simple requests without looking at all** (local intent routing),
- stream a plan **one command per line** and execute the line the moment it is complete,
- put a deterministic gate in front of every action.

Canopy is that architecture in Rust. It is not a Skydive clone in speed; it is a clean, auditable, dependency-light implementation you can run from a terminal or wire into any MCP client.

| | Canopy | A Swift/Python desktop app clone | Skydive |
|---|---|---|---|
| Form factor | 1 binary: CLI + MCP stdio server | app + runtime | ChatGPT desktop app |
| Engine tests run without a screen | ✅ | usually no | — |
| macOS only | yes (v0.1) | yes | yes |
| Continuous video / realtime audio | ❌ (public APIs can't) | ❌ | ✅ |
| Fast path without a model | ✅ English + 中文 | ✅ | n/a |
| Safety gate | deterministic classifier + confirm | varies | vendor safety stack |
| License | MIT | MIT / Apache-2.0 | closed |

See [docs/design-notes.md](docs/design-notes.md) for the reading notes behind this — Freefall, localdive, Opensky, OpenSky — and exactly what was borrowed from whom.

## Quick start

Requirements: macOS 14+, Rust **1.78+**, Xcode Command Line Tools (for the Swift toolchain's linker). macOS only for the platform layer; the engine and MCP server build everywhere.

```bash
git clone https://github.com/WilShi/canopy && cd canopy
cargo build --release
./target/release/canopy doctor
```

`canopy doctor` tells you what is missing. You need two permissions in **System Settings → Privacy & Security**:

- **Screen Recording** — for `screencapture`
- **Accessibility** — for synthetic mouse/keyboard input

Then:

```bash
# 1. config: $HOME/Library/Application Support/canopy/config.toml
./target/release/canopy config --init

# 2. a model: any OpenAI-compatible chat endpoint with vision
export CANOPY_API_KEY=sk-...
export CANOPY_MODEL=gpt-5.2                      # optional
export CANOPY_BASE_URL=https://api.openai.com/v1 # or OpenRouter / Ollama / LM Studio

# 3. look around (no key needed)
./target/release/canopy observe --out /tmp/screen.jpg

# 4. do something
./target/release/canopy run "open Calendar and check whether I have a meeting at 3pm"
```

Install the binary on your PATH with `cargo install --path crates/canopy-cli`.

### Commands

| Command | What it does |
|---|---|
| `canopy run "<goal>"` | Screenshot → plan → act loop until `done` |
| `canopy observe --out f.jpg` | Take a screenshot, print size / frontmost app / fingerprint |
| `canopy act "click 120 240" "key enter"` | Run explicit command lines through the gate |
| `canopy talk` | Voice loop: record → Whisper-compatible transcription → run |
| `canopy mcp` | MCP server on stdin/stdout |
| `canopy doctor` | Permissions and environment check |
| `canopy config [--init]` | Print effective config (key redacted) / write a starter file |
| `canopy demo` | Offline scripted transcript (no network, no screen) |

Global flags: `--model`, `--base-url`, `--policy dry_run|review|auto`, `--max-steps N`, `--ax` (add a short accessibility summary), `--config PATH`.

## The command language

Plans are plain text, **one command per line**. The parser strips code fences and list markers, ignores prose, and refuses to guess on malformed commands.

```text
click 512 318 [left|right|middle]
double_click 512 318
move 400 300
drag 100 100 400 300
scroll down [amount]          # up | down | left | right
type "some text"
key cmd+space                 # cmd | ctrl | alt | shift + one key
wait 500ms
open_app Safari
open_url https://example.com
say "all done"
done <one-line summary>
fail <reason>
```

Coordinates are pixels in the **screenshot you were shown** (the engine attaches exactly one image per round; earlier screens are summarized as `SCREEN CHANGED` / `SCREEN UNCHANGED`). The platform maps them back to display points.

## Safety

`policy.rs` is a deterministic classifier — not a model — and it sits **in front of every action**:

| Mode | Behaviour |
|---|---|
| `dry_run` | Plan and print, touch nothing |
| `review` *(default)* | Safe actions run; anything `sensitive` / `dangerous` **waits for you** |
| `auto` | Everything runs |

What the classifier looks at:

- `type` text containing `delete`, `send`, `pay `, `submit`, `purchase`, `transfer`, `overwrite`… → **sensitive** (or dangerous)
- `key enter` / `cmd+q` / `cmd+delete` → **sensitive** (enter can submit a form)
- everything else → safe

In review mode the CLI prompts on the terminal (`[y] approve · [n] deny · [s] stop`); over MCP the task pauses in `waiting_confirmation` and is answered by `canopy_confirm`.

**Honest limits:** the gate is a substring classifier, not a semantic judge. Use `review` or `dry_run` on anything you care about. `canopy stop` / Ctrl-C is a between-steps check today, not a global hotkey.

## MCP: let another agent drive Canopy

`canopy mcp` is a stdio JSON-RPC 2.0 MCP server. Add it to any MCP client:

```bash
claude mcp add canopy -- /path/to/canopy mcp
```

```json
{ "mcpServers": { "canopy": { "command": "/path/to/canopy", "args": ["mcp"] } } }
```

Tools:

| Tool | Purpose |
|---|---|
| `canopy_observe` | Screenshot + size + frontmost app (image returned as an MCP image block) |
| `canopy_act` | Run explicit command lines through the gate |
| `canopy_run_task` | Hand it a goal; runs in the background; returns a task id |
| `canopy_task_status` | Task log, summary, pending confirmation, optional wait |
| `canopy_confirm` | Approve / deny the pending risky action |
| `canopy_pending` | What is the current confirmation request? |
| `canopy_stop` | Cancel the running task |
| `canopy_doctor` | Permission / environment report |
| `canopy_say` | Speak text with macOS `say` |

This is the "big brain + reflex arc" pattern: your agent plans, Canopy looks at pixels and presses keys.

## How it works

```
goal → IntentRouter (no model, no screenshot) ──hit──▶ gate → act
         │ miss
         ▼
   observe (screencapture → sips → JPEG data URL + frontmost app + fingerprint)
         ▼
   LLM stream ── line complete ──▶ parse → gate → confirm? → execute → log
         ▼
   new screenshot → changed? → next round … until done | fail | max_steps
```

Four crates:

| Crate | Role |
|---|---|
| `canopy-core` | command grammar, policy gate, intent router, prompt builder, SSE client, engine. **No platform code.** |
| `canopy-platform` | macOS: `screencapture`+`sips`, `enigo` (CGEvent) for input, JXA for screen metrics / frontmost app, `say`. Stub elsewhere. |
| `canopy-mcp` | stdio MCP server, task records, confirmation queue |
| `canopy-cli` | the `canopy` binary: config, terminal approver, voice loop |

More detail: [docs/architecture.md](docs/architecture.md).

### What has been measured

- `canopy observe` end to end from a shell: **321 ms** — includes starting the process, `screencapture` (~180 ms), `sips` downscale/JPEG (~50 ms), JXA app+screen query (~120 ms). (Apple M3 Max, macOS 15.7, 1470×956 pt @2x → 1440×936 JPEG.)
- Fast path `scroll down` / `copy` / `open Safari` (English or 中文): **zero screenshots, zero model calls** — the same reason Opensky measured a scroll at ~266 ms.
- 44 tests, all offline: 31 core unit tests, 4 streaming-loop integration tests against a local SSE mock, 6 MCP tests, 3 key-combo tests.

No speed claim larger than that. A model round is one screenshot + one LLM stream — nowhere near Skydive's 17×.

## Limitations

- **macOS only.** The platform layer is macOS; the core engine, CLI parsing and MCP server build anywhere.
- **No continuous video, no realtime audio.** Public model APIs don't offer that channel; a screenshot per round is the honest ceiling.
- **No overlay window** (no "about to click here" annotation), no menu-bar app.
- **Voice is cloud Whisper**, not local; requires ffmpeg and microphone permission.
- **Accessibility summary is shallow** (window title) and off by default (`--ax`).
- **`canopy talk` is experimental** — the recording path depends on your terminal having microphone permission.
- No global hotkey yet: cancellation is checked between steps.

## Roadmap

- [ ] global hotkey stop / pause on mouse move
- [ ] optional accessibility tree excerpts (candidate elements) in the prompt
- [ ] small decider model for quick yes/no questions (the Freefall / localdive trick)
- [ ] local Whisper or SenseVoice for voice
- [ ] a tiny screen overlay for dry run
- [ ] Linux X11 platform (the trait is waiting)

## Development

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test --workspace          # 44 tests, no network, no screen
```

Layout:

```
crates/canopy-core/   grammar · gate · router · prompt · llm client · engine
crates/canopy-platform/ macOS capture, input, JXA, doctor
crates/canopy-mcp/    stdio JSON-RPC server
crates/canopy-cli/    the canopy binary
docs/                 architecture.md · design-notes.md
```

The integration test `crates/canopy-core/tests/streaming_loop.rs` starts a local
TCP server that speaks SSE like an OpenAI-compatible provider and asserts that
commands are executed **while the stream is still being read**, that garbage
lines are skipped, and that a review-mode denial never reaches the platform.

## License

MIT © [WilShi](https://github.com/WilShi)
