# Canopy vs Freefall (and the rest of the open-source Skydive wave)

Checked on 2026-12-16. [Freefall](https://github.com/walidboulanouar/freefall) is the biggest of
the open-source Skydive alternatives (~13k stars, Python brain + Swift app, MIT). This page is an
honest gap analysis: where Freefall is ahead, where Canopy is different, and what we did about it.

## Where Freefall is ahead

| Area | Freefall | Canopy (v0.3.0) |
|---|---|---|
| Voice input | Hold ⌃Space from any app; live mic with partial transcripts; local STT models (parakeet / canary / whisper, auto-downloaded); STT providers OpenAI / DeepSeek / Gemini / local | 🎤 button in the bar + ⌥⇧Space: record one clip → configurable ASR → fills the goal box (optionally auto-runs); CLI `canopy talk`. No streaming partials, no one-click local model download |
| Screen | ScreenCaptureKit continuous, change-gated stream; multi-display; exclude an app | one 1024-wide screenshot per round; single display |
| Decision model | separate cheap model for yes/no (is this for me? done? risky?) | none — every step is a planner round |
| Modes | Dry-run / Background / Drive / Guide (explains + points, never acts) | review / auto / dry_run policies; always real mouse & keyboard (Drive-like) |
| Accessibility | target app's elements numbered `#N`; act by number; re-check before acting | `--ax` adds only `App — window title` (off by default) |
| Companion overlay | cursor companion, pending-action pill + countdown, guide arrows, highlights | none (the floating bar is the only chrome) |
| Pointer lane | optional pointer model (Dexter) to resolve "click the Apply button" | none |
| Provider breadth | 15+ providers incl. OpenAI Responses, Anthropic, Gemini, Gemini Live, OpenAI Realtime, OpenRouter, DeepSeek, Ollama, LM Studio, vLLM, ChatGPT plan via Codex CLI | any OpenAI-compatible chat endpoint (covers most); one model per run; ASR separately configurable (whisper-compatible or Qwen3-ASR chat) |
| Safety niceties | Esc twice stops everything; moving mouse/keyboard interrupts (Drive/Dry-run); password fields never read; per-app notes; Private mode (one app only); confirmations only for irreversible actions | deterministic gate + review confirmations; Esc stops; policies; no password-field detection, no per-app notes, no Private mode |
| App | menu-bar app with onboarding, Settings, Keychain, model picker, doctor --ping | floating bar (AppKit + WKWebView) + optional dashboard; config is TOML/env/flags; `canopy doctor` |
| Observability | six clocks JSONL per action; replay; bench | summary step/action/elapsed counters |
| Platforms | macOS + Windows/Linux preview | macOS (tested) + Linux X11 / Windows backends (0.4.0, compile-checked, experimental) |
| Distribution | .dmg; 13k stars | source (cargo) + GitHub release tarball |

## Where Canopy is different (or ahead)

- **One small Rust binary.** Core engine, CLI, MCP server and UI server are a few MB, no Python
  venv, no Swift app; the 560 pt bar is a 76 KB Objective-C helper. Freefall needs a Python brain
  + a Swift app + a model runtime.
- **OpenAI-compatible by design** — one base_url/model/api_key covers DashScope, OpenRouter,
  Ollama, LM Studio, vLLM, and any compat server.
- **Config-first**: every knob is a TOML field + env var + CLI flag (see [configuration.md](configuration.md)).
  No settings dialog, but everything is scriptable.
- **Verification-first**: 56 offline tests, a sandbox E2E page and a dated verification report.
- **Simple, auditable safety gate** — deterministic classifier, no LLM in the safety path.
- **Fast path** covers English + Chinese phrases (scroll, tabs, copy/paste, open app/url, key
  combos, refresh, full screen, …) with zero screenshot and zero model call.

## What we added in v0.3.0 after this comparison

- 🎤 **voice input in the bar** + ⌥⇧Space; configurable ASR:
  - `voice.api = "transcribe"` — OpenAI-compatible `/audio/transcriptions` (whisper-1, Groq
    whisper-large-v3, a local whisper.cpp server, ...)
  - `voice.api = "chat"` — audio-capable chat models via `input_audio` (Qwen3-ASR-Flash on
    DashScope: model `qwen3-asr-flash`; qwen-omni models)
  - `voice.language`, `voice.seconds`, `voice.auto_send`, `voice.record_command`, and
    CANOPY_VOICE_* env vars
- `--config PATH` now actually works (it was a dead flag — bug found while testing voice).
- `/api/voice` runs in its own thread so the 8 s recording does not freeze `/api/state` polling.

## 0.5.0 (this round)

- **Accessibility element tree** (`--ax`): macOS System Events walk → up to 30 elements
  (role, label, centre) from the largest window; prompt explains to click the centre.
- **Decision model** (`--decider` / `decider.enabled`): cheap judge after each action round.
- **app_notes** and **private_apps** guard.

## 0.6.0 (this round)

- **Settings page** (/settings): form editing of every knob, provider presets, live save to config.toml.
- **Dock icon + app menu** (⌘, Settings · ⌘Q Quit), ⚙ / ⏻ buttons in the bar, menu-bar item kept.
- New ink-on-paper logo (SVG + NSImage) and warm-paper restyle of the bar, settings and dashboard (it follows Skydive's own warm-white / ink / sky-blue language); quitting stops the server too.

## Still missing (roadmap, in rough priority order)

1. **Pointer interrupt** — pause/stop when the user moves the mouse or types.
2. **Companion overlay / guide mode** — show where it is about to act.
3. **Password-field exclusion**, onboarding + settings UI, continuous change-gated stream.
4. **Local STT model download** (whisper.cpp / parakeet) — today you run a whisper server
   yourself.
5. **Benchmark suite / per-action clocks**; harden the Linux/Windows backends on real desktops.

(0.5.0 closed the earlier accessibility-tree, decision-model, per-app-notes and private-mode
gaps.)

## 0.4.0 (this round)

- Linux (X11: xdotool + scrot/grim/ImageMagick) and Windows (PowerShell screenshots + user32 input)
  platform backends; whole workspace compile-checked for both targets in CI (Windows cross-check on macOS).
- `canopy setup` / `canopy providers`: presets for dashscope, openai, openrouter, ollama, lmstudio,
  vllm, custom — local models need no key. Wizard writes config.toml (with .bak backup).


See also: [Second review (0.6.0), 2026-12-16](second-review.md) — remaining gaps, measured speed numbers, optimisation shortlist.


See also: [MiniSkydive review (2026-12-17)](miniskydive-review.md) — the new MiG-NJU open-source Skydive exploration (streaming ASR, screen watch, 128K memory, ink overlay).
