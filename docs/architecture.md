# Architecture

Canopy is five small crates and one loop.

```
                    ┌──────────────────────────────────────────┐
 user goal ────────▶│  canopy-core · Engine::run               │
                    │                                          │
                    │   1. IntentRouter  (no model, <1 ms)     │
                    │   2. observe → screenshot + app + AX     │
                    │   3. LLM stream → one line per command   │
                    │   4. Gate → confirm? → execute           │
                    │   5. remember result, observe again...   │
                    └────────────┬──────────────┬──────────────┘
                                 │              │
                       ┌─────────▼──────┐  ┌────▼─────────────┐
                       │ canopy-platform│  │ canopy-mcp       │
                       │  macOS:        │  │  stdio JSON-RPC  │
                       │  screencapture │  │  9 tools, tasks  │
                       │  sips, enigo   │  │  confirm queue   │
                       │  JXA, say      │  └──────────────────┘
                       └────────────────┘
                       ┌────────────────┐  ┌───────────────────────────┐
                       │ canopy-cli     │  │ canopy-ui                 │
                       │ run / observe  │  │ localhost HTTP + embedded │
                       │ act / talk ... │  │ page · live screen · feed │
                       └────────────────┘  └───────────────────────────┘
```

## The loop in detail

1. **Fast path first.** `IntentRouter` handles a fixed list of phrases
   (`scroll down`, `copy`, `open Safari`, 向下滚动, 复制…) with *no screenshot
   and no model call*. This is the same trick the open-source Skydive clones
   converged on: Opensky measured a scroll at ~266 ms because nothing left the
   machine. If the router returns `None`, we fall through to the model.
2. **Observe.** `screencapture -x` → `sips -Z <screenshot_width>` (default 1024) → a data URL,
   plus the frontmost app name and screen point size. The image is hashed, so
   the next step knows whether the screen actually changed. One screenshot is
   attached per request (newest only), keeping image tokens flat per task.
3. **Plan as text, one command per line.** The system prompt is a contract, not
   a suggestion: `click 120 400`, `type "hello"`, `key cmd+space`,
   `done summary`. A streaming response is split on newlines as it arrives
   (`LineBuffer`) and each complete line is parsed, gated and executed
   immediately — the click runs while the model is still writing the second
   command.
4. **Gate.** A deterministic classifier (`policy.rs`) tags each command
   `safe | sensitive | dangerous`. In `review` mode risky actions block on an
   `Approver`: stdin prompt for the CLI, a `ConfirmSlot` Condvar for MCP
   (`canopy_pending` / `canopy_confirm`). `dry_run` plans but never executes;
   `auto` skips the gate.
5. **Feedback.** The results of the step become the next prompt:
   `RESULTS: click 120 400: ok | SCREEN CHANGED.` The loop stops on
   `done` / `fail`, on `max_steps`, or on cancellation.

## Boundaries

- `canopy-core` knows *nothing* about macOS. The `Platform` trait is the only
  door to the machine, which is why the loop is unit-tested with a
  `ScriptedPlatform` and an SSE mock server (`tests/streaming_loop.rs`).
- `canopy-platform` is the only crate with `unsafe`-adjacent behaviour, and it
  is all process calls: `screencapture`, `sips`, `osascript` (JXA), `open`,
  `say`, plus CGEvent through `enigo`. No daemon, no Swift build target.
- `canopy-mcp` is transport + task bookkeeping. Each `canopy_run_task` spawns
  one thread, one `Engine`, and stores its log in `TaskRecord`.
- `canopy-cli` is wiring: config precedence, `TerminalApprover`, voice loop, `ui` launcher.
- `canopy-ui` is the window: a localhost HTTP server + the embedded `/` dashboard page and
  `/bar` compact page, with task/event state for the feed; `UiPlatform` wraps the platform to
  remember the last screenshot. `canopy-ui/native/canopy-bar.m` is the small AppKit panel
  (NSPanel + WKWebView) that hosts `/bar` by default.

## Why not video, why not realtime audio?

Skydive streams the desktop as video and microphone audio into the model. That
works because OpenAI owns both the model and the inference stack. The public
APIs reachable from a plug-in don't offer that channel: Gemini Live caps video
at ~1 fps (the Opensky author measured a screen change taking nearly a second
to be seen), and the OpenAI realtime APIs are turn-based about screenshots.

So Canopy does what every open-source Skydive clone in December 2026 did:

- look on demand, in a single screenshot per model round;
- answer *most* requests without looking at all (the fast path);
- stream the plan line-by-line so the first action isn't held hostage by the
  rest of the response;
- keep the safety gate synchronous, in front of every action.

What this does **not** get you: Skydive's 17–26× response speed. What it does
get you: a working, auditable, dependency-light computer-use loop you can drive
from a terminal or any MCP client.

## Test surface

- 31 unit tests in `canopy-core` (grammar, gate, router, prompt building,
  line buffering, engine loop with scripted platform)
- 4 integration tests with a local SSE provider: streaming execution, invalid
  line recovery, review-mode denial, fast-path bypass
- 6 MCP tests (initialize, tools/list, notifications, errors, act, refusal)
- 3 key-combo tests
- 5 UI-state tests in `canopy-ui` (snapshot shape, task lifecycle on a null platform)
- All offline: no real model, no real screen, no network.
