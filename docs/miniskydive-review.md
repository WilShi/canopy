# MiniSkydive review — 2026-12-17

Repo: <https://github.com/MiG-NJU/MiniSkydive> · site: <https://miniskydive.github.io>
• Apache-2.0 • ~73★ at first look (created 2026-12-15/16, pushed 12-16) • 1 release (macOS .dmg)
• Swift app 19 files + Python brain ~8.3k lines (27 modules) + 12 pytest files

"An Open-Source Exploration of OpenAI's Skydive" — tagline "You Speak, I Act". A 7×24
always-on macOS desktop agent: local streaming ASR, continuous screen watching, a fast/slow
dual model loop, 128K rolling memory and an ink/caption overlay.

Site claims: response latency ≈320 ms, peak 5 desktop actions/s, 128K rolling window,
200+ interaction traces, persistent local memory.

## What is actually in the code

| Area | Implementation |
|---|---|
| Audio → text | **Silero ONNX VAD** (30 ms frames, start 90 ms, hangover 300 ms), **SenseVoice-Small int8 local streaming ASR** via sherpa-onnx (~20 ms partial latency, zero API key, auto-cached); remote HTTP ASR optional; partials every 250 ms from 300 ms |
| "Act before you finish" | partial transcript → `submit_partial_speech()` → early safe actions (`early_action_on_partial`, min 3 chars, ≤5 per utterance); user speech pauses dispatch (barge-in) |
| Loop | **fast action** stream (no CoT, 768 max tokens, lines execute as they stream) → **slow reflection** (reasoning low, 6144 max, JSON: task_completed / should_continue / next_action_plan / confidence) after every task; `escalate` command |
| Screen watch | continuous ScreenCaptureKit + change detection (watch interval 0.6 s / change ≥3 %; active stream 0.12 s / 1.2 %); a change triggers the fast model; `noop` skips reflection |
| Memory | 128K token append-only window designed for 100 % KV prefix cache; rollover at 90 % → compact to 50 % (timestamped summaries + `history.txt` + frame seq); "recall by time range" directive; run history window in app |
| Overlay | Metal ink: pen / marker / circle / ellipse / label / caption / clear; draw mode ⌥D; Liquid-Glass caption bar (macOS 26); floating companion |
| Actions | big grammar: click/double/right/drag/scroll(pixels)/type/press/hotkey/mouse_down/up + overlay verbs + `bash` on the slow path (30 s, 12 tool rounds) + wait/noop/escalate |
| App | SwiftUI: ScreenCaptureEngine, MicCaptureEngine, global hotkeys (Esc×2 pause, ⌃Space mute, ⌥Space panel, ⌥D draw), KeychainStore, History/Settings windows, DMG |
| Integration | local server :8790 with live `POST /v1/config`; MCP server (327 lines) + SKILL.md for Codex / Claude Code / Antigravity; install script |
| Tests | 12 pytest files: streaming dispatch, partial ASR, KV-cache memory, history recall, proactive watch, API, MCP, session isolation, ink/captions |

## Side by side with Canopy 0.8.0

| Capability | MiniSkydive | Canopy 0.8.0 |
|---|---|---|
| Voice | local streaming ASR + VAD, partials, early action, barge-in | one-shot ASR after VAD-silence (ffmpeg silencedetect) |
| Screen input | continuous change-gated stream + proactive watch | one screenshot per step (720px default, JPEG direct) |
| Loop | fast stream + slow reflection after every task | streamed plan lines + optional decider (default off) |
| Context | 128K rolling, KV-cache-aware compaction | `history_steps` 6 (messages trimmed) |
| History | persisted `history.txt` + frames; recall by time | in-memory only (last 24 tasks, lost on restart) |
| Overlay | Metal ink / captions / draw mode | floating bar only |
| Shell | bash tool in slow path | no shell command |
| Keys | Keychain | plaintext config.toml |
| App | SwiftUI .app + .dmg, 4 hotkeys | ObjC bar + Chrome settings; no .app/DMG |
| Extension | MCP server + SKILL.md (Codex/Claude/Antigravity) | MCP server stdio (9 tools) |
| Chinese UI | README bilingual; app strings mostly English | 中文 / English switch, auto |
| Voice reply | via `say` command chosen by model | `voice.speak` default on (auto-speaks summary) |
| Safety | dry_run, Esc×2, user pause | review/auto/dry_run gate, risky phrases, dangerous keys, private apps, app notes, AX tree, pointer interrupt |
| Engine | Python + Swift | Rust single binary, 3-platform backends (Linux/Windows CLI), 69 tests, 3-target CI |
| Providers | any OpenAI-compatible vision LLM + ASR | provider presets (DashScope/OpenAI/OpenRouter/Ollama/LM Studio/vLLM) + decider |

## What is worth borrowing (priority)

1. **Streaming ASR + VAD + early action** — the biggest UX gap. Their 320 ms headline is
   mostly "local partial ASR + cached frame + fast stream". Canopy can start with a streaming
   ASR (sherpa-onnx SenseVoice / an OpenAI-compatible WS ASR) and act on stable partials.
2. **Persistent run history / computer memory** — timestamped JSONL + screenshots + a history
   window + "recall by time" (we currently lose everything on restart).
3. **Proactive screen watch** — change-gated background watcher and a "watch this for me"
   goal mode; we already compute fingerprints.
4. **Reflection after every task** — their low-thinking checker reads the whole context;
   ours is an optional decider (off by default).
5. **Overlay ink + caption** — biggest native work: click highlight / guide arrow / caption
   bubble; start with a simple AppKit marker rather than Metal.
6. **Controlled bash tool** — useful for "run this" goals, behind the risk gate.
7. **Keychain, .app/DMG packaging, SKILL.md + plugin manifest, hotkeys (mute/draw).**

## Where Canopy stays ahead

- Rust single binary (no Python env), provider presets, settings page with 中文/English UI.
- Safety stack: policy gate + risky phrases/dangerous keys + private apps + app notes + AX tree +
  pointer interrupt (mouse moves pauses) — MiniSkydive has only dry_run / Esc.
- Fast intent path (no model for common commands), benchmark script, 69 tests / CI cross-target
  clippy, documented verification.
- Voice replies are on by default; MiniSkydive relies on the LLM emitting a `say` command.

## Note on its claims

"≈320 ms response latency" and "5 actions/s" are site claims (no benchmark harness in the repo
to verify); "20 ms partial ASR" is the SenseVoice sherpa-onnx streaming claim. Treat as
directional. Their code is young (created the day before this review, 1 release, shallow history).
