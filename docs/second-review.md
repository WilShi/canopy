## Second review — 2026-12-16 (v0.6.0)

Sources: the OpenAI Skydive launch page (openai.com/index/meet-skydive), Opensky's published
benchmarks, Freefall/OpenDive/open-skydive READMEs, and our own measurements.

### 1. Feature gaps that remain

| Capability | Skydive | Freefall / Opensky | Canopy 0.6.0 |
|---|---|---|---|
| Screen input | live video stream of the whole desktop | Freefall: continuous change-gated ScreenCaptureKit stream | one screenshot per step |
| Voice | streaming audio tokens, switch text/voice mid-session | Opensky: Gemini Live / Realtime streams; local Whisper | one 8 s clip → ASR → transcript (no partials, no barge-in) |
| Interrupt | stop button, Esc twice, same shortcut; mouse always wins; auto-pause before risky actions | Esc twice; mouse/keyboard pauses; countdown pill | Esc in bar, ■ stop; no pointer interrupt, no countdown |
| Overlay | drawings + annotations on the screen (circle where to click), custom colours | Freefall guide mode; OpenDive companion pointer | none (only the bar) |
| Modes | Drive-like only | Freefall: dry-run / background / drive / guide | review / auto / dry_run |
| Accessibility | vision + AX hybrid (implied) | Freefall: numbered AX elements #N | opt-in JXA tree (native/Electron); Chrome web content needs chrome://accessibility |
| Pointer | adjustable mouse speed | pointer lane / companion | no pointer model |
| Password fields | never read | Freefall: never read | not implemented |
| Multi-display / exclude app | entire desktop | Freefall: multi-display, --exclude-app | main display only |
| Providers | GPT-6 family | 15+ incl. Live / Realtime / Anthropic / Gemini | any OpenAI-compatible chat endpoint |
| Onboarding / installer | ChatGPT app, plan gated | signed dmg, onboarding, Keychain | CLI + doctor + /settings; no signed app |
| Local models | — | Opensky/Ollama committed with benchmarks | presets only; no runtime manager, no local STT download |
| Benchmarks / replay | — | Opensky public benchmarks; Freefall six clocks JSONL | summary timings only |
| MCP | — | Freefall HTTP MCP with bearer | stdio only |

Still missing from the earlier roadmap: pointer interrupt, overlay / guide mode, password-field
exclusion, continuous change-gated stream, local STT download, per-action clocks & benchmark.

### 2. Effect & speed numbers

Our measurements (qwen4-max via DashScope, Apple M3, 1470×956 display):

| Stage | Canopy |
|---|---|
| fast path (no model, no screenshot) | **12 ms** scroll · **5 ms** open url |
| observe (screencapture + sips, 1024 px) | **361 ms** (adds ~0.3 s electron AX, ~2.5 s Chrome AX) |
| LLM round, thinking low (default) | **2.33 s** total · 1.65 s first token · 16 reasoning tokens |
| LLM round, enable_thinking=false | **2.10 s** |
| LLM round, thinking auto | 3.65 s |
| 2-step sandbox task (type + submit) | **7 s** low → **5 s** off |
| image tokens | 1024 → 674 · 720 → 332 (prompt 1048 → 706) |

External benchmarks (Opensky, published): whisper+Codex scroll **266 ms**; Gemini Live 1.31 s;
Ollama qwen3-vl:2b 1.14 s; qwen3-vl:8b 4.94 s. Skydive claims >10× faster than the previous
ChatGPT computer-use loop, by streaming live video and audio instead of screenshot round trips.

Where we lose time / quality:
1. Every step is capture → wait → model → act. At 2.3 s a round dominates the budget; Skydive has
   the screen/voice already in the model's stream.
2. Voice is a fixed 8 s clip: you wait the rest of the 8 s even if you stopped talking.
3. We sleep 140 ms after each action, then re-capture; no adaptive "wait until the screen settles".
4. Image tokens are 674 at 1024; 720 px halves that (332) for ~0.1–0.3 s faster rounds.
5. Chrome AX costs +2.5 s per look and only gives content when Chrome's accessibility mode is on.
6. No prompt caching, no live audio, no speculative/pre-emptive capture.
7. Default thinking=low costs ~0.2 s vs off (16 reasoning tokens) — small quality tradeoff.
8. Voice latency = recording (up to 8 s) + ffmpeg start + ASR round (a Qwen3-ASR call ~1 s).

### 3. Optimisation shortlist (ordered by payoff)

1. **VAD auto-stop voice** — ffmpeg silencedetect, stop on silence instead of fixed 8 s (expect
   voice latency from ~8 s+ to ~2–4 s).
2. **Adaptive screen settle** — after an action poll the fingerprint every 50 ms until stable
   instead of sleeping 140 ms then capturing (saves ~100–400 ms per step, avoids stale frames).
3. **Default screenshot_width 720** (option stays) — 332 vs 674 image tokens, ~0.1–0.3 s per round.
4. **Cheaper capture** — use screencapture JPEG directly / ScreenCaptureKit window capture, skip
   the PNG→sips round trip (361 ms → target <100 ms), add multi-display support.
5. **Pointer interrupt** — poll cursor position; any user movement pauses the next action
   (Skydive's "mouse always wins").
6. **Overlay/guide mode** — draw the next click point + label; a teach/"show me where" mode
   (Skydive's annotations / Freefall guide).
7. **AX set-of-mark** — number elements in the screenshot and accept \`click #3\` using the AX
   centre; enable Chrome via accessibility mode hint.
8. **Prompt/context diet** — cache system prompt + history prefix where the provider supports
   prompt caching; trim history to the last 3–4 steps; drop self-knowledge whenever irrelevant.
9. **Decider** — default it to a small/cheap model (or heuristic "screen matches done") and only
   call it when the plan looks terminal — it saves whole rounds when it fires.
10. **Voice + vision in one loop** — barge-in while running: a second utterance interrupts and
    re-plans (OpenDive/Skydive style).
11. **Benchmark harness** — a repeatable 5-task latency scorecard (fast path, observe, round,
    2-step) so each optimisation is measured, like Opensky's docs/latency.md.


### Done in 0.7.0

- screenshots default to 720 (332 image tokens) + direct JPEG capture
- voice auto-stops on silence (ffmpeg silencedetect, voice.silence_ms)
- pointer interrupt: moving the mouse pauses before the next step
- scripts/bench.py latency scoreboard
