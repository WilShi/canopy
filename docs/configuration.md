# Configuration

Canopy is meant to be configured from a file, an environment variable, or a flag — in that
order of precedence:

**CLI flag  >  environment variable  >  config file  >  default**

The config file is TOML. On macOS it lives at
`~/Library/Application Support/canopy/config.toml` (override with `CANOPY_CONFIG` or `--config`).

```bash
canopy config --init   # write a starter config file (does not overwrite)
canopy config          # print the effective config (API key redacted)
```

## Top-level

| key | default | what it does |
|---|---|---|
| `policy` | `"review"` | `review` = run safe actions, ask before risky ones; `auto` = run everything; `dry_run` = plan only, touch nothing |
| `max_steps` | `12` | maximum plan/act rounds in one task |
| `history_steps` | `30` | how many previous rounds stay in the prompt as text |
| `history_images` | `3` | how many recent history steps also carry their screenshot (0 = text-only history) |
| `context_budget_tokens` | `60000` | rough token budget for the history part of the prompt; oldest steps are dropped to fit (set 120000 for 128K-window models) |
| `watch_interval_ms` | `0` | continuous screen watch: capture every N ms while idle (0 = off) |
| `watch_instruction` | `""` | when the screen changes while watching, start this goal (empty = refresh live preview only; 15 s cooldown) |
| `ui_language` | `auto` | interface language: `auto` (follow the system), `en`, `zh` |
| `screenshot_width` | `1024` | width (px) of the screenshot sent to the model; height follows the display aspect ratio. 1024×666 on a 1470×956 display (674 image tokens). 720 costs only 332 — set it if you prefer speed over detail |
| `model.detail` | `"low"` | vision detail hint passed to `image_url` (low / high / auto) |
| `pointer_interrupt` | `true` | pause the task before the next step if the pointer moved after our own action (> 14 px) — "the mouse always wins" |
| `ax_summary` | `false` | send the accessibility element tree (role, label, centre) with every look — see [Accessibility](#accessibility-ax-element-tree) |
| `no_fast_path` | `false` | disable the local intent router (always call the model) |
| `show_stream` | `false` | print the model's raw plan lines (same as `run --show-stream`) |
| `extra_risky_phrases` | `[]` | extra substrings in typed text that should trigger a confirmation |
| `dangerous_keys` | `[]` | extra key combos treated as dangerous |
| `self_knowledge` | `"auto"` | inject the "About Canopy" block: `auto` (only when the goal is about Canopy), `always`, `never` |
| `app_notes` | `{}` | per-app notes appended to the planner prompt: app-name substring → text |
| `private_apps` | `[]` | app-name substrings where Canopy refuses to look or act |
| `decider.enabled` | `true` | cheap judge model: after actions, ask whether the goal is DONE (default on since 0.9.0) |
| `decider.model` / `base_url` / `api_key` | `""` | empty = reuse the planner model / endpoint / key |
| `decider.max_tokens` | `32` | reply budget for the judge |

## [model]

| key | default | what it does |
|---|---|---|
| `model` | `"gpt-5.2"` | model id at your endpoint |
| `base_url` | `"https://api.openai.com/v1"` | any OpenAI-compatible endpoint (DashScope, OpenRouter, Ollama, LM Studio …) |
| `api_key` | `""` | API key (prefer `CANOPY_API_KEY`) |
| `temperature` | unset | sampling temperature; omitted by default |
| `max_tokens` | `512` | hard cap on output tokens for one planning call |
| `timeout_secs` | `90` | HTTP timeout for one model call |
| `detail` | `"low"` | image detail hint (low / high / auto) |
| `thinking` | `"low"` | thinking budget for reasoning-capable models: `auto` (send nothing, provider default) · `off` (`enable_thinking=false`) · `low` · `high` · `xhigh` (`reasoning_effort`) |

### Latency knobs (measured against qwen4-max, DashScope)

| setting | prompt tokens / round | one round (same screenshot & prompt) |
|---|---|---|
| `thinking = "auto"` (provider default = high) | 1680 | 3.65 s |
| `thinking = "low"` (default) | 1680 | 2.33 s |
| `thinking = "off"` | 1680 | 2.10 s |
| `screenshot_width = 1440` | 1681 (1307 image) | — |
| `screenshot_width = 1024` (default since 0.9.0) | 1048 (674 image) | — |
| `screenshot_width = 720` | 706 (332 image) | — |

A full sandbox task (2 steps, "type hello canopy and submit"): `thinking=auto` 7 s,
`low` 7 s, `off` 5 s — all three succeeded. Pick `off` for speed and `high`/`xhigh` for
hard, ambiguous tasks.

## [voice]

| key | default | what it does |
|---|---|---|
| `model` | `"whisper-1"` | transcription model for `canopy talk` |
| `base_url` | `"https://api.openai.com/v1"` | transcription endpoint |
| `api_key` | `""` | transcription key (falls back to the model key) |
| `record_command` | `""` | shell command to record a clip; `%s` is replaced by the output path. Empty = use `ffmpeg` |
| `seconds` | `8` | max clip length per turn |
| `speak` | `true` | speak the task summary aloud with the system voice when a task finishes (voice reply) |
| `silence_ms` | `1200` | auto-stop the default ffmpeg recorder after this much silence (`0` = always wait `seconds`); uses ffmpeg `silencedetect` and stops the recording gracefully |
| `auto_send` | `true` | after a voice transcript fills the bar input, run it immediately (default since 0.10.0; set false to only fill the box) |
| `speak` | `false` | speak status messages |

## Environment variables

All of these override the config file; CLI flags override them.

| variable | sets |
|---|---|
| `CANOPY_CONFIG` | path to the config file |
| `CANOPY_BASE_URL` | `model.base_url` |
| `CANOPY_MODEL` | `model.model` |
| `CANOPY_API_KEY` | `model.api_key` |
| `OPENAI_API_KEY` | `model.api_key` fallback when `CANOPY_API_KEY` is empty |
| `CANOPY_POLICY` | `policy` |
| `CANOPY_MAX_STEPS` | `max_steps` |
| `CANOPY_SCREENSHOT_WIDTH` | `screenshot_width` |
| `CANOPY_THINKING` | `model.thinking` |
| `CANOPY_DETAIL` | `model.detail` |
| `CANOPY_MAX_TOKENS` | `model.max_tokens` |
| `CANOPY_TEMPERATURE` | `model.temperature` |
| `CANOPY_TIMEOUT_SECS` | `model.timeout_secs` |
| `CANOPY_HISTORY_STEPS` | `history_steps` |
| `CANOPY_HISTORY_IMAGES` | `history_images` |
| `CANOPY_DEBUG_PROMPT` | print each step's message/image count to stderr (debug) |
| `CANOPY_SELF_KNOWLEDGE` | `self_knowledge` |
| `CANOPY_AX` | `ax_summary` (1/true to enable, 0 to disable) |
| `CANOPY_PRIVATE_APPS` | `private_apps` (comma-separated app names) |
| `CANOPY_DECIDER_ENABLED` | `decider.enabled` |
| `CANOPY_DECIDER_MODEL` | `decider.model` |
| `CANOPY_BAR_BIN` | path to the `canopy-bar` helper for `canopy ui` |

## CLI flags (global)

| flag | sets |
|---|---|
| `--model M` | `model.model` |
| `--base-url URL` | `model.base_url` |
| `--policy P` | `policy` |
| `--max-steps N` | `max_steps` |
| `--thinking MODE` | `model.thinking` (auto / off / low / high / xhigh) |
| `--screenshot-width N` | `screenshot_width` |
| `--ax` | `ax_summary = true` |
| `--decider` | `decider.enabled = true` |
| `--config PATH` | config file path |

## Recipes

```bash
# fastest: no thinking tokens, smaller screenshots
canopy --thinking off --screenshot-width 720 run "打开 Safari 并访问 example.com"

# most accurate: full thinking and a larger screenshot
canopy --thinking high --screenshot-width 1440 run "整理这个表格里的异常行"

# review mode with extra confirmation phrases
#   extra_risky_phrases = ["发送", "提交", "付款"]

# no fast path (always plan with the model)
canopy --no-fast-path …                    # per `run` flag
# or: no_fast_path = true in config.toml

# tell the model about Canopy itself even when the goal doesn't mention it
#   self_knowledge = "always"
```


## Speech-to-text providers (voice input)

`canopy ui`'s 🎤 button (and the ⌥⇧Space global shortcut) records one clip with `ffmpeg`
(avfoundation) and transcribes it with the `[voice]` model. `canopy talk` does the same in a
terminal loop. Two API shapes are supported:

### A. `api = "transcribe"` — OpenAI-compatible `/audio/transcriptions`

```toml
[voice]
api = "transcribe"
model = "whisper-1"
base_url = "https://api.openai.com/v1"
api_key = "sk-..."
language = "zh"
```

Other endpoints that speak the same protocol:

| provider | base_url | model |
|---|---|---|
| OpenAI | `https://api.openai.com/v1` | `whisper-1` / `gpt-4o-mini-transcribe` |
| Groq | `https://api.groq.com/openai/v1` | `whisper-large-v3` |
| local whisper.cpp server | `http://127.0.0.1:8178/v1` | anything (ignored by whisper.cpp) |
| any OpenAI-compatible ASR server | its `/v1` | its model id |

### B. `api = "chat"` — audio-capable chat model (`input_audio`)

Qwen3-ASR-Flash on DashScope (there is no `/audio/transcriptions` there — the ASR model is called
through `/chat/completions` with an `input_audio` content part):

```toml
[voice]
api = "chat"
model = "qwen3-asr-flash"
base_url = "https://dashscope.aliyuncs.com/compatible-mode/v1"
api_key = "sk-..."          # or CANOPY_VOICE_API_KEY
language = "zh"             # becomes asr_options.language
```

This was verified end-to-end against DashScope: a `say`-generated wav → transcript
(`"Hello, canopy. Please open."`).

### Env variables for voice

| variable | sets |
|---|---|
| `CANOPY_VOICE_API` | `voice.api` (`transcribe` / `chat`) |
| `CANOPY_VOICE_MODEL` | `voice.model` |
| `CANOPY_VOICE_BASE_URL` | `voice.base_url` |
| `CANOPY_VOICE_API_KEY` | `voice.api_key` (falls back to the planner key) |
| `CANOPY_VOICE_LANGUAGE` | `voice.language` |
| `CANOPY_VOICE_SECONDS` | `voice.seconds` |
| `CANOPY_VOICE_AUTO_SEND` | `voice.auto_send` |
| `CANOPY_VOICE_SILENCE_MS` | `voice.silence_ms` |
| `CANOPY_UI_LANGUAGE` | `ui_language` (`auto` / `en` / `zh`) |
| `CANOPY_POINTER_INTERRUPT` | `pointer_interrupt` (0 / false to disable) |

### Microphone permission

The process that runs `canopy ui` (your terminal) needs Microphone access in
System Settings → Privacy & Security → Microphone. The first `canopy talk` / 🎤 may trigger the
prompt. If you prefer another recorder, set `voice.record_command` to a shell command with `%s`
for the output path (e.g. `rec -q -t wav %s trim 0 8`).


## Provider presets: `canopy setup`

```bash
canopy providers                                            # list presets
canopy setup --provider ollama --model qwen3-vl:8b --yes    # local Ollama, no key
canopy setup --provider lmstudio --yes                      # http://localhost:1234/v1
canopy setup --provider vllm --model my-vision-model --yes  # http://localhost:8000/v1
canopy setup --provider dashscope                           # qwen4-max
canopy setup --provider openrouter --model openrouter/auto
canopy setup --provider openai --model gpt-5.2
```

| preset | base_url | suggested model | key env |
|---|---|---|---|
| `dashscope` | https://dashscope.aliyuncs.com/compatible-mode/v1 | qwen4-max | DASHSCOPE_API_KEY |
| `openai` | https://api.openai.com/v1 | gpt-5.2 | OPENAI_API_KEY |
| `openrouter` | https://openrouter.ai/api/v1 | openrouter/auto | OPENROUTER_API_KEY |
| `ollama` | http://localhost:11434/v1 | qwen3-vl:8b | — (local) |
| `lmstudio` | http://localhost:1234/v1 | local-model | — (local) |
| `vllm` | http://localhost:8000/v1 | local-model | — (local) |
| `custom` | anything | anything | CANOPY_API_KEY |

`canopy setup` is interactive unless you pass flags / `--yes`. It backs up an existing config to
`config.toml.bak`, writes the new one, and tells you the next command (`canopy doctor`, `canopy ui`).
Local setups need no API key; pick a vision-capable model in Ollama / LM Studio / vLLM.

### Platforms

macOS is the tested backend. Linux (X11: `xdotool`, `scrot`/`import`/`gnome-screenshot`/`grim`,
`xdg-open`, `spd-say`) and Windows (PowerShell screenshots; user32 input) are compile-checked in CI
but experimental. The floating bar UI is macOS-only; on Linux/Windows use the CLI / MCP server.


## Accessibility (AX) element tree

`--ax` (or `ax_summary = true` / `CANOPY_AX=1`) sends a bounded element list with each look:

```
WINDOW: Canopy Sandbox
[1] AXWindow "Canopy Sandbox" @ 735,467
[3] AXButton "关闭按钮" @ 14,52
[8] AXStaticText "Canopy Sandbox" @ 735,51
```

The numbers are just labels; the `@x,y` centre is what you click. The walk takes the largest window,
goes 3 levels deep and lists at most 30 elements (role + name/title/description + centre).
Native AppKit / Electron apps expose good trees; Chrome's page content appears only when Chrome's
accessibility mode is on (chrome://accessibility) and the walk is slow there (~2.5 s per look).
If Accessibility permission is missing, the list is simply empty. Off by default because of that
latency.

## [decider] — optional decision model

After a round of actions a cheap judge looks at the new screenshot and answers `DONE <summary>`
or `CONTINUE <reason>` (it cannot act). On by default since 0.9.0 (reflection); one cheap
extra call per round. Turn it off with `decider.enabled = false` / `CANOPY_DECIDER_ENABLED=0`.

```toml
[decider]
enabled = true
# model / base_url / api_key: empty = reuse the planner model
max_tokens = 32
```

```bash
canopy --decider run "…"           # force-enable; CANOPY_DECIDER_ENABLED=0 disables
```

## App notes and private apps

```toml
[app_notes]
"Chrome" = "Always use the address bar for URLs; this log-in is a test account."
"Notes"  = "One note called Inbox is the scratchpad."

private_apps = ["1Password", "Keychain Access"]
```

`app_notes` adds the text to the system prompt only while that app is frontmost.
`private_apps` stops the task with a clear `fail` *before* the screenshot is sent to the model.
Env: `CANOPY_PRIVATE_APPS="1Password,Keychain Access"`.


## Pointer interrupt

After each round of actions Canopy records where the cursor is. At the start of the next round it
reads the pointer again (macOS: CoreGraphics `CGEventGetLocation`, <1 ms; Linux: `xdotool`,
Windows: `GetCursorPos`). If it moved more than 14 px, the task fails with
`paused: the user moved the pointer` before calling the model. Turn off with
`pointer_interrupt = false` / `CANOPY_POINTER_INTERRUPT=0`.

## Voice auto-stop

The default ffmpeg recorder adds `silencedetect=noise=-35dB:d=<silence_ms/1000>` to the
avfoundation stream. When ffmpeg reports `silence_start` (i.e. the silence lasted that long),
Canopy sends SIGINT so ffmpeg finishes the wav and returns immediately instead of waiting out
`voice.seconds`. Tested with a 0.6 s tone + 4 s silence clip: stops around 1.7 s, not 6 s.
Set `voice.silence_ms = 0` to always record the full length (custom `record_command` recordings
are not affected either way).

## Benchmark

```bash
python3 scripts/bench.py            # fast path + observe, no network
python3 scripts/bench.py --llm      # also times one dry-run model round
```

Prints median milliseconds and `--json` for tooling. Use it to compare before/after changes.


## Interface language

`ui_language` is `auto` (default), `en`, or `zh`. `auto` follows the browser / WebView locale
(`navigator.language`). Change it from **Settings → Interface language** — the settings page, the
floating bar and the dashboard all re-render in the new language; no restart is needed. The
translations live in `crates/canopy-ui/assets/i18n.js` (English source string → 简体中文) and are
applied by a small DOM walker plus `canopyT()` for strings built in JS.

## Voice reply

When `voice.speak` is true (default), a finished task's summary is spoken with the system voice:
`say` on macOS, `spd-say` / `espeak` on Linux, SAPI on Windows. It runs in a background thread so it
never blocks the next task. Turn it off in **Settings → Voice → Speak the result aloud** or with
`voice.speak = false` / `CANOPY_VOICE_SPEAK=0`. Cancelled tasks are not spoken.


## Streaming voice

The bar's mic button (and ⌥⇧Space) now streams: ffmpeg writes raw 16 kHz mono PCM, Canopy detects
speech by energy (-42 dBFS), asks the configured ASR model for a partial transcript every ~300 ms
and writes it straight into the bar's input box; after `silence_ms` of silence (or the
`voice.seconds` cap) it transcribes the full clip and returns the final text. With
`voice.auto_send` (default true) the goal then runs immediately. `CANOPY_VOICE_INPUT_FILE` lets
tests replay a wav file through the exact same pipeline (used for the E2E in verification §21).

## History

Finished tasks are appended to `history.jsonl` next to `config.toml`. The UI restores the last
24 on startup (deduped by id), and `canopy history [--limit N]` prints them in the terminal.

Tests never write this file (`cfg!(test)` guard).


## Shell and highlight

`shell "command"` runs the string through `sh -c` with a 20 s timeout, capturing exit code,
stdout and stderr (truncated to ~1200 chars) into the RESULTS line. The gate treats every shell
command as **Sensitive**: in `review` it asks first, `auto` runs it, `dry_run` only plans.

`highlight X Y [text]` spawns the tiny `canopy-overlay` helper (built by `scripts/build_bar.sh`)
which draws a translucent click-through ring + label at those screenshot coordinates for ~1.6 s.
Use it to point the user at something ("look here", "this button").

## Screen watch

With `watch_interval_ms > 0` (Settings → Behavior → Screen watch interval) a background thread
captures a frame every N ms while no task is running: the dashboard's live screen stays fresh and
screen changes are detected. If `watch_instruction` is non-empty, a change starts a task with
that goal (15 s cooldown). Default off.

## Keychain

API keys entered in Settings go to the macOS login Keychain (service `canopy`, accounts model /
voice / decider) when `security` is available; they are cleared from `config.toml`. On load, an
empty key falls back to the Keychain. Keys already present in `config.toml` keep working.
