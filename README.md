# <img src="docs/assets/logo.svg" width="34" alt="Canopy logo"> Canopy

**Talk to your Mac.** An open-source, Rust take on real-time computer use — the idea behind [OpenAI's Skydive](https://openai.com/index/meet-skydive/), rebuilt as one binary, a tiny command language, and an MCP server any agent can drive.

[![CI](https://github.com/WilShi/canopy/actions/workflows/ci.yml/badge.svg)](https://github.com/WilShi/canopy/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.78%2B-orange.svg)](Cargo.toml)
[![Tests](https://img.shields.io/badge/tests-85%20offline-informational.svg)](#verification)

**Screenshot → plan → act → screenshot**, in a loop. Simple commands never touch a model. Risky actions go through a deterministic gate. Everything streams, so the first click fires while the model is still writing the second command.

<sub>English · [简体中文](README.zh-CN.md)</sub>

![A real Canopy run: vision loop with qwen4-max](docs/assets/terminal-run.png)

<sub>A real run, 2026-12-16 — qwen4-max sees the page, clicks the text field, types "hello canopy", clicks Submit, reads the confirmation, and says done. 6.54 s wall time. Full evidence: [docs/verification.md](docs/verification.md).</sub>

---

## Contents

- [What it is](#what-it-is) · [Why another one?](#why-another-one) · [Screenshots](#screenshots) · [The window](#the-window-canopy-ui) · [Voice input](#voice-input) · [Platforms & local models](#platforms--local-models) ·
  [Quick start](#quick-start) · [Commands](#commands) · [The command language](#the-command-language) ·
  [How it works](#how-it-works) · [Safety](#safety) · [MCP](#mcp-let-another-agent-drive-canopy) ·
  [Verification](#verification) · [Limitations](#limitations) · [Roadmap](#roadmap) ·
  [Development](#development) · [FAQ](#faq) · [Credits](#credits) · [License](#license)

> **New in 0.2.0** — the compact floating bar: `canopy ui` docks a 560 pt Skydive-style bar at the bottom of your screen. [See it →](#the-window-canopy-ui)
>
> **New in 0.2.1** — the model now knows Canopy's own settings, commands and shortcuts (ask it how to change the model), and the bar fixes the UX issues from a live trial: focus returns to the input after a task, the first click after switching apps is no longer swallowed, the watch pane refreshes its screenshot, and missing API keys show a hint.
>
> **New in 0.2.2** — latency knobs you can tune: `model.thinking` (default `low`), `screenshot_width` (default 1024), `model.max_tokens` 512, self-knowledge only when relevant, tighter output guidance, more fast-path shortcuts — full [configuration reference](docs/configuration.md).
>
> **New in 0.13.0** — first-run UX: the bar has an **Edit menu** (⌘C / ⌘V / ⌘A / ⌘Z work in the input instead of beeping), a **first-run permission panel** (Screen Recording / Accessibility with one-click “Open Settings”; Run opens the missing pane), the default policy is now **auto** (no per-action confirmations — `review` is still in Settings), and the app is signed with a **stable designated requirement** so macOS TCC grants survive rebuilds.
>
> **0.12.1** — fix: quitting the bar from the Dock (Quit AppleEvent) now also stops the background UI server.
>
> **New in 0.12.0** — the last small items: **early action on partial voice** (a safe fast-path intent runs while you are still speaking), **MCP over HTTP** (`canopy mcp --http 8797 [--token …]`, 9 tools, bearer auth), a **SKILL.md** + `plugin/install_plugin.sh` for Claude Code / Codex, and a real **Canopy.app + DMG** (`scripts/package_app.sh`: launcher, AppIcon.icns, ad-hoc signed). Also fixed the stale blue-gradient `logo.svg` (README now shows the ink logo).
>
> **New in 0.11.0** — parity pass: **`shell "command"`** (sh -c, 20s timeout, review asks), **`highlight X Y [text]`** (transient ring + label overlay), **long-context budget** (`context_budget_tokens` 60k default, history 30 steps / 3 screenshots, drops oldest to fit), **continuous screen watch** (`watch_interval_ms` + `watch_instruction`), **macOS Keychain** for keys set in Settings, and `canopy history --search`.
>
> **New in 0.10.0** — usability pass: **streaming voice** (live partial transcript in the bar while you speak, then the final text fills the input), **`voice.auto_send` now defaults to true** (speak → it runs), **persistent history** (`history.jsonl` survives restarts; the dashboard restores recent tasks; `canopy history` lists them), and a prompt rule for questions/chat (`done <answer>` without clicking).
>
> **New in 0.9.0** — effect pass after studying MiniSkydive: the last 2 history steps now carry **their screenshots** in the prompt (`history_images`, default 2) so the model can compare before/after; the **reflection judge (decider) is on by default**; `screenshot_width` is back to **1024** (720 still works — set it for speed); prompt rules now tell the model to read where a click actually landed.
>
> **New in 0.8.0** — **UI language switch**: Settings has an **Interface language** selector (`Auto` / `English` / `中文`, config `ui_language`), and the bar, dashboard and settings page all follow it. **Voice replies**: `voice.speak` (default on) now speaks the task summary with the system voice when a task finishes — a real voice reply, not just text. Also fixed: old leaf/indigo favicons, a `macОS` typo.
>
> **New in 0.7.0** — speed & interruption pass: screenshots now default to **720 px** and JPEG capture is direct (no PNG round trip); voice recording **auto-stops on silence** (`voice.silence_ms`, default 1200); **moving the pointer pauses the task before the next step** (`pointer_interrupt`, default on); `scripts/bench.py` latency scoreboard.
>
> **New in 0.6.0** — the **Settings page**: click ⚙ in the bar (or go to `/settings`) to edit model, voice, policy, decider and privacy from a form — saved to `config.toml`, no restart. New ink-on-paper logo, a **Dock icon** with app menu (⌘, Settings · ⌘Q Quit), ⚙ / ⏻ buttons in the bar, and quitting now also stops the UI server.
>
> **New in 0.5.0** — **accessibility element tree** (`--ax`: role, label, centre — the model can click the centre), an optional **decision model** (`--decider`: a cheap judge asks "is the goal done?" after each round), **per-app notes** (`app_notes`) and a **private-apps guard** (`private_apps`). 62 tests.
>
> **New in 0.4.0** — Linux (X11) and Windows platform backends (experimental, compile-checked), `canopy setup` / `canopy providers` presets for OpenAI, DashScope, OpenRouter, Ollama, LM Studio, vLLM; docs for local models.
>
> **New in 0.3.0** — **voice input**: the 🎤 button in the bar (or ⌥⇧Space) records a clip and a speech-to-text model you configure (Whisper-compatible /audio/transcriptions, or Qwen3-ASR-Flash via `input_audio`) fills the goal box. See [Voice input](#voice-input) and [comparison with Freefall](docs/comparison.md).

## What it is

Canopy lets a model **look at your screen and use your Mac**, while you watch:

- **It sees**: a downscaled screenshot (1024×666 by default, see `screenshot_width`), the frontmost app, an optional accessibility line, plus the screenshots from the last 2 history steps.
- **It plans**: the model answers with a handful of plain-text lines — `click 512 318`, `type "hello"`, `done`.
- **It acts**: real CGEvent mouse and keyboard, `open_app`, `open_url`, `say`.
- **It loops**: after each round a fresh screenshot is compared with the old one; `SCREEN CHANGED` / `SCREEN UNCHANGED` go back into the prompt.
- **It stops**: on `done`, `fail`, `max_steps`, cancellation, or when you refuse a risky action.

Everything is one Rust binary. No Electron app, no Python venv, no Swift target. It has three faces: a CLI, a **desktop window** (`canopy ui`), and a **stdio MCP server** — so you can type a goal, watch the screen, and let any agent (DeepSeek Harness, Claude Code, Codex, Cursor…) call it.

## Why another one?

Skydive's speed comes from OpenAI's private stack: a live video feed of the desktop plus microphone audio going straight into a model. You cannot buy that channel through a public API — the open-source clones that appeared in the 48 hours after launch ([Freefall](https://github.com/walidboulanouar/freefall), [localdive](https://github.com/EschatiaLabs/localdive), [Opensky](https://github.com/saadkamal/opensky), [OpenSky](https://github.com/icodehq/opensky)) all came to the same conclusion, and all built the same thing instead:

1. look on demand (one screenshot per model round),
2. **answer simple requests without looking at all** (local intent routing),
3. stream a plan **one command per line**, executing each line the moment it is complete,
4. put a deterministic gate in front of every action.

Canopy is that architecture in Rust. It is not a Skydive clone in speed; it is a clean, auditable, dependency-light implementation you can run from a terminal or wire into any MCP client.

| | Canopy | Swift/Python desktop clone | Skydive |
|---|---|---|---|
| Form factor | 1 binary: CLI + stdio MCP server | app + runtime | ChatGPT desktop app |
| Engine tests run without a screen | ✅ | usually no | — |
| macOS only | yes (v0.1) | yes | yes |
| Continuous video / realtime audio | ❌ (public APIs don't offer it) | ❌ | ✅ |
| Fast path without a model | ✅ English + 中文 | ✅ | n/a |
| Safety gate | deterministic classifier + confirm queue | varies | vendor safety stack |
| License | MIT | MIT / Apache-2.0 | closed |

Read the notes behind this: [docs/design-notes.md](docs/design-notes.md).
A detailed gap analysis against Freefall (the biggest open-source alternative): [docs/comparison.md](docs/comparison.md).

## Screenshots

| | |
|---|---|
| ![Architecture](docs/assets/architecture.png) | ![Sandbox page](docs/assets/sandbox.png) |
| **The loop in one picture.** IntentRouter first; on a miss, observe → LLM stream → gate → execute → look again. | **The E2E sandbox page.** A local page with six input tasks; the page records each event via `fetch()`, so success is asserted from data, not from screenshots. |
| ![canopy doctor](docs/assets/doctor.png) | ![Terminal run](docs/assets/terminal-run.png) |
| **`canopy doctor`** — the permission/environment check you run first. | **A real vision-model run.** qwen4-max, 2 steps, 6.54 s. |

None of these screenshots contain personal data: the terminal images are rendered from
sanitised text, and the sandbox page is a local file. The real-desktop testing also used a
fresh Chrome profile with an app window at (0,0) — see [docs/verification.md](docs/verification.md).

## The window: `canopy ui`

`canopy ui` is the small, Skydive-style surface: a **560 pt wide floating bar** docked at the
bottom centre of the screen — no dashboard, no browser tab, no window chrome. It stays out of
your way until you call it.

![Canopy bar — idle](docs/assets/bar-idle.png)

The look follows OpenAI Skydive's own visual language: warm paper, ink black, one sky-blue accent.

```bash
canopy ui              # local server + the floating bar (⌃⌥Space shows/hides it)
canopy ui --no-open    # serve only; print the URL
canopy ui --dashboard  # the full-page dashboard in a Chrome app window (optional)
```

![Canopy bar — needs your OK](docs/assets/bar-confirm.png)

- **Type a goal, press ↵.** The bar stays one line while it works and shows the current step
  and last action; `■` stops it. A `▾` button unfolds a small watch pane (screenshot + feed)
  inside the bar — it only grows when you ask.
- **A risky action stops at the bar.** The bar grows an amber strip with the exact command,
  its risk and **Deny** / **Approve**. Nothing happens until you click. `Esc` denies, `⌘↵` approves.
- **⌃⌥Space** shows or hides the bar from anywhere. The **Dock icon** has Settings… (⌘,), Show/Hide and Quit Canopy (⌘Q); there is also a menu-bar item, though macOS hides menu-bar extras when the bar is full.
- **⚙** opens the settings page in your browser; **⏻** quits the bar and the local server together.
- The bar is a borderless, always-on-top AppKit panel (does not steal focus, drag it by its
  background). It resizes itself to its content and remembers its bottom edge.
- **Ask it about itself**: the system prompt carries an `About Canopy` block (current model/policy/config path, how to change them, commands, shortcuts, limits) — "how do I change the model?" is answered directly, with no clicking around.
- The safety level is the one you launched with: `--policy auto` (default), `review` or `dry_run`
  (e.g. `canopy ui --policy review`).
- When the bar is not built, `canopy ui` falls back to the dashboard page; build the native
  helper with `bash scripts/build_bar.sh` (uses `clang`, no Swift toolchain needed).

The optional dashboard (`canopy ui --dashboard`) is the big page described in [docs/ui.md](docs/ui.md):

![Canopy dashboard](docs/assets/ui-done.png)

### How it works

`canopy ui` starts the localhost HTTP server (same API as the dashboard: `/api/state`,
`/api/run`, `/api/confirm`, `/api/stop`, `/api/screen.jpg`) and spawns `canopy-bar` with the
URL. The bar is a ~76 KB Objective-C binary: an `NSPanel` + `WKWebView` pointing at `/bar`, a
single embedded HTML page (no external assets, `127.0.0.1` only).

```
canopy ui
  ├─ UiState (Arc<Mutex>) ── tasks, events, screen snapshot, ConfirmSlot, CancelFlag
  ├─ tiny_http on 127.0.0.1:random ── /bar, / (dashboard), /api/*
  └─ canopy-bar http://127.0.0.1:PORT/bar  ── 560pt NSPanel + WKWebView, ⌃⌥Space hotkey
```

## Settings

Every setting is editable from a local settings page: click the **⚙** button in the bar, the
**Settings** link on the dashboard, or open `http://127.0.0.1:PORT/settings` directly. Change
anything and press **Save changes** (⌘S).

![Canopy settings page](docs/assets/settings.png)

- **Model** — base URL, model id, API key, thinking / detail / max tokens / timeout / temperature,
  plus one-click provider presets (DashScope, OpenAI, OpenRouter, Ollama, LM Studio, vLLM, custom).
- **Voice** — API shape (transcribe / chat), model, base URL, key, language, seconds, auto-send,
  custom recorder command.
- **Behavior** — policy, max steps, screenshot width, history, self-knowledge, accessibility tree,
  decision model and its model/base URL/max tokens.
- **Privacy & app notes** — private apps, app notes, risky phrases, dangerous key combos.

Saving writes `config.toml` and applies to the next task — no restart. API keys are only written
when you type a new one; keys that came from environment variables are never copied to disk.
The page has no external assets and talks to the same localhost API (`GET /api/config`,
`POST /api/config`).

## Voice input

`canopy ui` has a **🎤 button** in the bar (and a global **⌥⇧Space** shortcut): it records one clip,
transcribes it with the speech-to-text model you configure, puts the text into the goal box, and —
— it runs straight away (`voice.auto_send`, true by default). `canopy talk` is the same pipeline as a
terminal loop.

Speech-to-text is configured separately from the planner model:

```toml
[voice]
api = "transcribe"        # transcribe = OpenAI-compatible /audio/transcriptions
model = "whisper-1"       # whisper-1 · Groq whisper-large-v3 · a local whisper.cpp server
base_url = "https://api.openai.com/v1"
api_key = ""              # falls back to the planner key when empty
language = "zh"           # optional ISO 639-1 hint; empty = auto-detect
seconds = 8               # clip length
auto_send = true          # run the transcript immediately (default since 0.10.0)
speak = true              # speak the task summary aloud when a task finishes
record_command = ""       # custom recorder, %s = output path. Empty = ffmpeg avfoundation
```

For DashScope's **Qwen3-ASR-Flash** (no separate Whisper endpoint needed):

```toml
[voice]
api = "chat"
model = "qwen3-asr-flash"
base_url = "https://dashscope.aliyuncs.com/compatible-mode/v1"
api_key = "sk-..."        # or CANOPY_VOICE_API_KEY
```

`transcribe` posts a multipart form to `/audio/transcriptions` (OpenAI, Groq, whisper.cpp …);
`chat` sends the clip as an `input_audio` part to `/chat/completions` (Qwen3-ASR-Flash, qwen omni).
Microphone permission belongs to the app that runs `canopy ui` (your terminal). Env:
`CANOPY_VOICE_API`, `CANOPY_VOICE_MODEL`, `CANOPY_VOICE_BASE_URL`, `CANOPY_VOICE_API_KEY`,
`CANOPY_VOICE_LANGUAGE`, `CANOPY_VOICE_SECONDS`, `CANOPY_VOICE_AUTO_SEND`.

All fields and recipes: [docs/configuration.md](docs/configuration.md#voice).

## Quick start

Requirements: macOS 14+, Rust **1.78+**, Xcode Command Line Tools. The engine and the MCP
server build on other platforms; the platform layer is macOS.

```bash
git clone https://github.com/WilShi/canopy && cd canopy
cargo build --release
./target/release/canopy doctor
```

`canopy doctor` tells you what is missing. You need two permissions in
**System Settings → Privacy & Security**:

- **Screen Recording** — for `screencapture`
- **Accessibility** — for synthetic mouse/keyboard input

Then:

```bash
# 1. config: ~/Library/Application Support/canopy/config.toml
./target/release/canopy config --init

# 2. a model: any OpenAI-compatible chat endpoint with vision
export CANOPY_API_KEY=sk-...
export CANOPY_MODEL=gpt-5.2                       # optional
export CANOPY_BASE_URL=https://api.openai.com/v1  # or DashScope / OpenRouter / Ollama / LM Studio

# 3. look around (no key needed)
./target/release/canopy observe --out /tmp/screen.jpg

# 4. do something
./target/release/canopy run "open Calendar and check whether I have a meeting at 3pm"
```

Prefer a small floating bar? `./target/release/canopy ui` (build it first: `bash scripts/build_bar.sh`).

Install on your PATH with `cargo install --path crates/canopy-cli`.
A prebuilt macOS arm64 tarball is on the [releases page](https://github.com/WilShi/canopy/releases).

> The verification for this release used **qwen4-max** through DashScope's OpenAI-compatible
> endpoint. Any vision-capable chat model that accepts `image_url` content and streams
> `choices[].delta.content` should work.

## Commands

| Command | What it does |
|---|---|
| `canopy run "<goal>"` | Screenshot → plan → act loop until `done` |
| `canopy observe --out f.jpg` | Take a screenshot; print size / frontmost app / fingerprint |
| `canopy act "click 120 240" "key enter"` | Run explicit command lines through the gate |
| `canopy talk` | Voice loop: record → Whisper-compatible transcription → run |
| `canopy mcp` | MCP server on stdin/stdout |
| `canopy ui` | Compact floating bar: goal input, one-line progress, confirmations (`--dashboard` for the big page) |
| `canopy doctor` | Permissions and environment check |
| `canopy config [--init]` | Print effective config (key redacted) / write a starter file |
| `canopy demo` | Offline scripted transcript (no network, no screen) |

Global flags: `--model`, `--base-url`, `--policy dry_run|review|auto`, `--max-steps N`,
`--thinking auto|off|low|high|xhigh`, `--screenshot-width N`, `--ax` (accessibility element tree), `--decider` (decision model), `--config PATH`.

`canopy run --show-stream` also prints each plan line, the gate decision and each observation
(that is what the screenshot above shows).

## History

Every finished task is appended to `history.jsonl` next to `config.toml`
(`~/Library/Application Support/canopy/history.jsonl` on macOS). Restart the UI and the dashboard's
RECENT list still shows them. In the terminal:

```bash
canopy history            # last 15 tasks (newest first)
canopy history --limit 50
```

## Canopy.app and DMG

`bash scripts/package_app.sh` assembles `dist/Canopy.app` from the release binaries
(`canopy-cli`, `canopy-bar`, `canopy-overlay`, `AppIcon.icns`, a tiny launcher) and builds a
drag-to-Applications DMG at `dist/Canopy-<version>-macOS-arm64.dmg`. Double-clicking Canopy.app
runs `canopy ui` on a free local port and shows the floating bar. Signing is ad-hoc — on first
launch, right-click → Open if Gatekeeper complains.

## Configuration

Every knob can be set from a flag, an environment variable, or the TOML config file (in that
precedence: CLI flag > env > `~/Library/Application Support/canopy/config.toml` > default).
`canopy config --init` writes a starter file; `canopy config` prints the effective config.

The full reference is [docs/configuration.md](docs/configuration.md). The knobs that affect speed:

| setting | default | effect |
|---|---|---|
| `model.thinking` | `low` | `auto` / `off` / `low` / `high` / `xhigh` — qwen4-max, same round: auto 3.65 s → low 2.33 s → off 2.10 s |
| `screenshot_width` | `1024` | image tokens: 1440 → 1307 · **1024 (default) → 674** · 720 → 332 |
| `model.max_tokens` | `512` | cap on output tokens for one planning call |
| `history_steps` | `6` | previous rounds kept in the prompt (text only) |
| `history_images` | `2` | how many recent history steps also carry their screenshot |
| `self_knowledge` | `auto` | inject the About-Canopy block only when the goal is about Canopy (`always` / `never` to override) |
| `model.detail` | `low` | image detail hint (low / high / auto) |
| `app_notes` | `{}` | per-app notes for the planner: `app_notes = { "Chrome" = "…" }` |
| `private_apps` | `[]` | app-name substrings: refuse to look or act while they are frontmost |
| `decider.enabled` | `true` | after actions, a cheap judge model asks whether the goal is DONE (on by default since 0.9.0) |

```bash
canopy --thinking off --screenshot-width 720 run "…"    # fastest
canopy --thinking high --screenshot-width 1440 run "…"  # most accurate
```

## Platforms & local models

| OS | backend | status |
|---|---|---|
| **macOS 14+** | screencapture + enigo (CGEvent) + JXA + `say` | the reference backend — tested end to end |
| **Linux (X11)** | `xdotool` input; `scrot` / ImageMagick `import` / `gnome-screenshot` / `grim` capture; `xdg-open`; `spd-say` | compile-checked; experimental — no desktop CI yet |
| **Windows 10+** | PowerShell + System.Drawing screenshots; user32 `SetCursorPos` / `mouse_event` / `keybd_event`; clipboard + SendKeys typing | compile-checked; experimental — no desktop CI yet |

Linux: `sudo apt install xdotool scrot imagemagick` (Wayland: `grim` or `gnome-screenshot`).
Windows needs only the built-in PowerShell. The floating bar is macOS-only (AppKit); on Linux/Windows
use the CLI and the MCP server.

### Local models & provider presets

This is all OpenAI-compatible, so a local server is just another `base_url`:

```bash
canopy providers                              # list the presets
canopy setup --provider ollama --model qwen3-vl:8b --yes
canopy setup --provider lmstudio --yes         # http://localhost:1234/v1
canopy setup --provider vllm --model my-model --yes
canopy setup --provider dashscope              # qwen4-max
canopy setup --provider openrouter --model openrouter/auto
```

Presets: `dashscope`, `openai`, `openrouter`, `ollama` (localhost:11434), `lmstudio` (localhost:1234),
`vllm` (localhost:8000), `custom`. `canopy setup` asks for model/base_url/key interactively unless you
pass flags (or `--yes`); it backs up an existing config.toml to `.bak`. Local presets need no API key.
For a fully local voice loop point `voice.base_url` at a local whisper.cpp server — see
[docs/configuration.md](docs/configuration.md#speech-to-text-providers).

## The command language

Plans are plain text, **one command per line**. The parser strips code fences and list markers,
ignores prose, and refuses to guess on malformed commands.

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
shell "ls -la"                # sh -c, 20 s timeout; review mode asks first
highlight 512 318 "click here"  # transient ring + label overlay
done <one-line summary>
fail <reason>
```

Coordinates are pixels in the **screenshot you were shown**. Each round attaches the current
screenshot plus the screenshots from the last `history_images` (default 3) steps, so the model can
compare before/after; older steps are text (`SCREEN CHANGED` / `SCREEN UNCHANGED`). The platform
maps them back to display points.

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

Five crates:

| Crate | Role |
|---|---|
| `canopy-core` | command grammar, policy gate, intent router, prompt builder, SSE client, engine. **No platform code.** |
| `canopy-platform` | macOS: `screencapture`+`sips`, `enigo` (CGEvent) for input, JXA for screen metrics / frontmost app, `say`. Stub elsewhere. |
| `canopy-mcp` | stdio MCP server, task records, confirmation queue |
| `canopy-cli` | the `canopy` binary: config, terminal approver, voice loop, UI launcher |
| `canopy-ui` | desktop UI: localhost HTTP server + embedded single-page app + task state |

More detail — prompt contract, streaming splitter, state machine: [docs/architecture.md](docs/architecture.md).

### What has been measured

On an Apple M3 / 24 GB / macOS 15.7.9 / 1470×956 pt @2x display:

- `canopy observe` end to end from a shell: **265–380 ms** per look — includes process start,
  `screencapture` (~180 ms), `sips` (~50 ms), JXA app+screen query (~120 ms).
- Fast path `scroll down` / `copy` / `open Safari` (English or 中文): **0.20 s** wall,
  **zero screenshots, zero model calls**.
- Vision loop (qwen4-max): one click task 2.8–4.9 s; two-step type+submit 5.1–6.3 s; 6/6 trials passed.

No speed claim larger than that. A model round is one screenshot + one LLM stream — nowhere near Skydive's 17×.

## Safety

`policy.rs` is a deterministic classifier — not a model — and it sits **in front of every action**:

| Mode | Behaviour |
|---|---|
| `dry_run` | Plan and print, touch nothing |
| `review` | Safe actions run; anything `sensitive` / `dangerous` **waits for you** |
| `auto` *(default)* | Everything runs |

What the classifier looks at:

- `type` text containing `delete`, `send`, `pay `, `submit`, `purchase`, `transfer`, `overwrite`… → **sensitive** (or dangerous)
- `key enter` / `cmd+q` / `cmd+delete` → **sensitive** (enter can submit a form)
- everything else → safe

In review mode the CLI prompts on the terminal (`[y] approve · [n] deny · [s] stop`); over MCP
the task pauses in `waiting_confirmation` and is answered by `canopy_confirm`.

**Honest limits:** the gate is a substring classifier, not a semantic judge. Use `review` or
`dry_run` on anything you care about. `canopy stop` / Ctrl-C is a between-steps check today,
not a global hotkey.

## MCP: let another agent drive Canopy

`canopy mcp` is a stdio JSON-RPC 2.0 MCP server. Add it to any MCP client:

A ready-made skill for Claude Code / Codex lives in [`plugin/canopy-computer-use/SKILL.md`](plugin/canopy-computer-use/SKILL.md)
(`plugin/install_plugin.sh claude|codex|all` copies it).

HTTP transport (optional bearer token):

```bash
canopy mcp --http 8797 --token $CANOPY_MCP_TOKEN
curl -s -X POST http://127.0.0.1:8797/mcp -H 'Authorization: Bearer '$CANOPY_MCP_TOKEN \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
```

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

This is the "big brain + reflex arc" pattern: your agent plans, Canopy looks at pixels and
presses keys. A worked example is in [examples/README.md](examples/README.md).

## Verification

All claims in this README were exercised on 2026-12-17; the full report is
[docs/verification.md](docs/verification.md).

| Check | Result |
|---|---|
| `cargo test --workspace` — 52 core + 4 SSE-loop + 6 MCP + 11 platform + 12 UI-state | **85 / 85 pass** |
| `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` | clean |
| Real macOS input against the sandbox page — click, double-click, right-click, CJK typing, Enter, scroll, drag | **8 / 8 pass** |
| `open_url` / `open_app` / `wait` | pass |
| Fast path `canopy run "scroll down"` | **0.20 s**, 0 screenshots, 0 model calls |
| Safety gate — review deny / approve, risky typing blocked | pass |
| Vision loop, `qwen4-max`: click 3/3, type+submit 3/3 | **6 / 6** |
| Vision loop, `qwen3-vl-plus`: click passed once, type+submit failed twice on the same wrong coordinate | **1 / 3** — honest note below |
| MCP: initialize / tools/list / act / background task / confirm flow / doctor | pass |
| UI (`canopy ui` bar + dashboard): /api/state, /api/run, confirm approve/deny, /api/stop; screenshots from real runs | pass |
| Error paths: missing key, bad key, empty goal, step exhaustion (exit 1 / 2) | pass |
| GitHub Actions ubuntu-latest + macos-latest: build, clippy, test | pass (both) |
| `canopy talk` voice loop | **not exercised** |

The interesting failure: **qwen3-vl-plus** clicked `527 251` twice instead of the text field,
then typed, pressed Enter (nothing focused), got no page event, and still reported "done".
That is a model grounding error, not a loop bug — and a reminder to verify outcomes and
prefer a stronger vision model. A weak model can self-report success.

Reproduce the offline + sandbox parts yourself:

```bash
cargo test --workspace
python3 scripts/sandbox/e2e.py --canopy ./target/release/canopy
```

## Limitations

- **Platforms:** macOS is the tested reference; Linux (X11) and Windows backends were added in 0.4.0 but are compile-checked only, not yet exercised on a live desktop. The floating bar is macOS-only.
- **No continuous video, no realtime audio.** Public model APIs don't offer that channel; a screenshot per round is the honest ceiling.
- **The interface is a small floating bar** (AppKit panel + WKWebView) plus an optional localhost dashboard — not a full macOS app. No click annotations/overlay outside the bar yet.
- **Voice input** (0.3.0): 🎤 in the bar or ⌥⇧Space records one clip, a configurable ASR model transcribes it and fills the goal box; `canopy talk` is the terminal loop. Needs `ffmpeg` + microphone permission. Streaming partial transcripts and local-model download are not implemented yet (run a whisper.cpp server and point `voice.base_url` at it).
- **Accessibility tree is opt-in** (`--ax` / `CANOPY_AX=1`): the macOS AX walk returns up to 30 elements (role, label, centre) for native/Electron apps; Chrome's web content appears only when Chrome's accessibility mode is on (chrome://accessibility), and the walk is slow there (~2.5 s per look).
- No global hotkey yet: cancellation is checked between steps.
- **Model choice matters** — see the qwen3-vl-plus note above.

## Roadmap

- [x] voice input in the bar with configurable ASR (whisper-compatible / Qwen3-ASR-Flash)
- [ ] streaming partial transcripts, local STT model download
- [ ] global hotkey stop / pause on mouse move
- [x] accessibility element tree with centres (`--ax`)
- [x] decision model ("is the goal done?") — `--decider` / `decider.enabled`
- [x] per-app notes (`app_notes`), private apps guard (`private_apps`)
- [x] Linux X11 + Windows backends (0.4.0, experimental)
- [ ] a tiny screen overlay / guide companion
- [ ] pointer interrupt: pause on mouse move
- [ ] password-field exclusion, onboarding / settings UI, benchmarks
- [ ] continuous change-gated screen stream

See [docs/comparison.md](docs/comparison.md) for the Freefall gap analysis behind this list.

## Development

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test --workspace          # 60 tests, no network, no screen
python3 scripts/sandbox/e2e.py  # real macOS input E2E (Chrome required)
bash scripts/build_bar.sh        # build the native floating bar (needs clang)
```

```
crates/canopy-core/      grammar · gate · router · prompt · llm client · engine
crates/canopy-platform/  macOS capture, input, JXA, doctor
crates/canopy-mcp/       stdio JSON-RPC server
crates/canopy-cli/       the canopy binary
crates/canopy-ui/        desktop UI: localhost server + embedded page + state
crates/canopy-ui/native/ canopy-bar.m — the AppKit floating bar (560 pt NSPanel + WKWebView)
scripts/sandbox/         local page + server + E2E driver
docs/                    architecture.md · design-notes.md · verification.md · ui.md · assets/
```

The integration test [crates/canopy-core/tests/streaming_loop.rs](crates/canopy-core/tests/streaming_loop.rs)
starts a local TCP server that speaks SSE like an OpenAI-compatible provider and asserts that
commands are executed **while the stream is still being read**, that garbage lines are
skipped, and that a review-mode denial never reaches the platform.

## FAQ

**Is this OpenAI's Skydive?**
No. Canopy is an independent, unaffiliated open-source project inspired by the launch post.
Skydive is a closed ChatGPT/macOS feature.

**Do I have to use OpenAI?**
No — any OpenAI-compatible `/chat/completions` endpoint with vision and streaming. The
verification used DashScope's `qwen4-max`; OpenRouter, Ollama and LM Studio work the same way.

**Why isn't it as fast as Skydive's 17×?**
Because the 17× comes from a private realtime video/audio inference channel, not from the
prompt. Canopy chooses the reachable trade-off: local fast path for simple commands + one
screenshot per model round. See [design-notes.md](docs/design-notes.md).

**Can it work offline?**
The fast path, `observe` and the sandbox tests are local. Planning needs a vision model
endpoint — point `CANOPY_BASE_URL` at a local one (Ollama/LM Studio) for a fully offline loop.

**What if the model clicks the wrong thing?**
It happens (see the qwen3-vl-plus row in Verification). Use `review`/`dry_run`, a stronger
vision model, a smaller `--max-steps`, and look at the transcript. `click` is cheap to undo;
that is why consequential actions go through the gate.

**Does it phone home?**
No telemetry. The screenshot goes only to the model endpoint you configure.

## Credits

This stands on the shoulders of the open-source Skydive wave (December 2026):
[Freefall](https://github.com/walidboulanouar/freefall),
[localdive](https://github.com/EschatiaLabs/localdive),
[Opensky](https://github.com/saadkamal/opensky),
[OpenSky](https://github.com/icodehq/opensky) — plus earlier building blocks:
[trycua/cua](https://github.com/trycua/cua), [UI-TARS-desktop](https://github.com/bytedance/UI-TARS-desktop),
[Bytebot](https://github.com/bytebot-ai/bytebot), [screenpipe](https://github.com/screenpipe/screenpipe).

Rust crates doing the heavy lifting: [enigo](https://github.com/enigo-rs/enigo) (CGEvent),
[ureq](https://github.com/algesten/ureq), [clap](https://github.com/clap-rs/clap),
[serde](https://github.com/serde-rs/serde).

## License

MIT © [WilShi](https://github.com/WilShi)
