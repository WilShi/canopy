# Verification report — Canopy 0.1.1

**Date:** 2026-12-16 · **Machine:** Apple M3, 24 GB, macOS 15.7.9, aarch64, 1470×956 pt display @2x
**Build:** Canopy 0.1.1, release profile
**Question this answers:** does it actually work — not just "do the unit tests pass"?

Every line marked **PASS** below was run on that machine on that date. Nothing here is a projection.

> **0.2.0 note:** this report documents the 0.1.1 build. 0.2.0 adds the `canopy ui` window, 5
> canopy-ui state tests (total 49) and the UI smoke test in §10. See [ui.md](ui.md) for the window.

---

## At a glance

| Area | What was checked | Result |
|---|---|---|
| Build & lint | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` | **pass** |
| Unit + integration | `cargo test --workspace` | **44 pass / 0 fail** (49 after the 0.2.0 UI tests) |
| Real macOS input (sandbox page) | click, double-click, right-click, unicode typing, Enter submit, scroll, drag | **8 / 8** |
| Screen capture | `canopy observe` — 1440×936 JPEG, frontmost app, fingerprint | **265–380 ms** per look |
| Fast path (no model) | `canopy run "scroll down"` | **0.20 s**, 0 screenshots, 0 model calls |
| Safety gate | review-mode stdin deny / approve; risky `type` and `key enter` | **pass** |
| App / URL | `open_url` reached the local server; `open_app Calculator` launched a process | **pass** |
| Vision loop | `qwen4-max` — click button 3/3, type+submit 3/3 | **6 / 6** (2.83–6.29 s) |
| Vision loop, weaker model | `qwen3-vl-plus` — click ok; type+submit failed twice on the same wrong coordinate | **1 / 3** — see §5 |
| MCP server | initialize, tools/list, observe, act, background run_task, task_status, confirm flow, doctor | **pass** |
| Error paths | missing key, bad key, empty goal, step budget exhausted; exit codes | **pass** |
| Cross-platform build | GitHub Actions ubuntu-latest + macos-latest | **pass** (both jobs, run 49704381640) |
| Voice loop (`canopy talk`) | recording + Whisper-compatible transcription | **not exercised** |

Screenshots from this session are in [`docs/assets/`](assets): terminal transcript, architecture, sandbox page, doctor.

---

## 1. Build, lint, static tests

```text
$ cargo fmt --all -- --check                  # clean
$ cargo clippy --all-targets -- -D warnings   # clean
$ cargo test --workspace
  canopy-core  unit tests ......... 31 passed
  streaming_loop (integration) ..... 4 passed
  canopy-mcp   unit tests .......... 6 passed
  canopy-platform key-combo tests .. 3 passed
  -------------------------------------------------
  44 passed; 0 failed
```

The four integration tests are not mocks of the loop, they *are* the loop: a local TCP
server speaks OpenAI-style SSE, and the test asserts that

1. commands are executed **while the stream is still being read** (before the response ends),
2. an invalid line is logged and skipped while the rest of the plan still runs,
3. a review-mode denial never reaches the platform,
4. the fast path never opens a connection at all.

## 2. Real macOS input — sandbox E2E

### Method

[`scripts/sandbox/e2e.py`](../scripts/sandbox/e2e.py) starts a local HTTP server that serves
[`page.html`](../scripts/sandbox/page.html), opens it in a Chrome **app window** with a fresh
temporary profile at (0,0), 1470×956 pt, then drives it through the real `canopy act` CLI.

Success is **never judged from a screenshot**. The page records each DOM event with
`fetch('/event?...')` and the driver asserts on that event log. (Screenshot interpretation is
what the vision-model test in §5 is for.)

Coordinate mapping, for the record:

- page JS reports `getBoundingClientRect()` centres plus `window.screenX/screenY`;
- `window.screenY` on macOS omits the menu bar and Chrome's title bar, so the viewport top is
  `screenY + (outerHeight − innerHeight)` = 38 + 28 = 66 pt;
- screen pt → screenshot px: `pt × 1440/1470`, `pt × 936/956` (from `canopy observe --json`);
- `canopy act` takes those screenshot pixels and the platform maps them back to display points.

### Result (committed script, fresh run)

```text
PASS  single click on Run sandbox check  @ (142,234) 0.27s
PASS  page counter incremented
PASS  double click on Double-click me
PASS  right click on drop box
PASS  type unicode text into the input field  typed=['canopy-你好 ok']
PASS  key enter submits the form
PASS  scroll down moves the page  scrollY=[170, 256, 306]
PASS  drag puck into drop zone  (637,594)->(845,593)

events seen: run_click dblclick rightclick typed submit scroll scroll scroll scroll scroll scroll scroll scroll drop
ALL SANDBOX CHECKS PASSED
```

That covers every input path in `canopy-platform`: `click`, `double_click`, right button,
`type` (with CJK + emoji-width text), `key enter`, `scroll`, `drag`, plus the mapping between
screenshot coordinates and display points.

Additionally, from the same session:

| Check | Evidence | Result |
|---|---|---|
| `open_url http://127.0.0.1:8787/done` | server recorded `nav_done` | pass |
| `open_app Calculator` | `pgrep -x Calculator` returned a PID; quit after | pass |
| `wait 500` | `ok wait 500 (505 ms)` | pass (within 1%) |
| `canopy observe` | 1440×936 image, frontmost `Google Chrome`, fingerprint | pass |

Run it yourself:

```bash
cargo build --release
python3 scripts/sandbox/e2e.py --canopy ./target/release/canopy
```

## 3. Fast path — no screenshot, no model

```text
$ /usr/bin/time -p canopy run "scroll down"
done in 0 step(s): fast path: scroll

✓ fast path: scroll
real 0.20
```

- Wall time **0.20 s**, including process start-up.
- Page recorded three `scroll` events (smooth-scroll animation).
- No HTTP request was made; no screenshot was taken. Same route covers `copy`, `open Safari`,
  `open github.com`, `向下滚动`, `复制` etc.

For comparison, a vision-model round on the same page takes 3–6 s end to end.

## 4. Safety gate

```text
$ printf 'n\n' | canopy --policy review act "key enter"
  ┌─ confirm ─────────────────────────────────────────────
  │ step 0 · sensitive action
  │ key enter
  │ sensitive action needs confirmation
  └ [y] approve   [n] deny   [s] stop the task
  > denied key enter

$ printf 'y\n' | canopy --policy review act "key enter"
  ...
  > ok   key enter  (217 ms) sent key enter
```

- `review` (default) blocks `key enter` / `cmd+q` / typed text mentioning delete/send/pay…
- denying means the platform is **never called** (asserted in the integration test
  `review_mode_asks_and_a_denial_does_not_execute`).
- over MCP the same gate becomes a `waiting_confirmation` task state — exercised in §6.
- `dry_run` prints `DRY click 10 10` and runs nothing; `--policy auto` executes.

## 5. Vision-model loop

Real screenshots, real model, real clicks. Provider: DashScope OpenAI-compatible endpoint.

### qwen4-max — 6 / 6

| Task | Trial | Result | Wall time |
|---|---|---|---|
| "Click the green *Run sandbox check* button on this page. Then stop." | 1 | PASS | 4.93 s |
| | 2 | PASS | 2.83 s |
| | 3 | PASS | 4.73 s |
| "Type hello canopy into the text field on the page and submit the form." | 1 | PASS | 5.06 s |
| | 2 | PASS | 6.29 s |
| | 3 | PASS | 5.32 s |

Success = the page's own event log contains `run_click` (first task) or `typed` + `submit`
with `hello canopy` (second task).

A captured two-step transcript (the one in the README screenshot):

```text
step 1/6
  observe 1440x936 in 337 ms · app Google Chrome · changed=false
  > click 762 233
  ok click 762 233  (272 ms, clicked 778,238)
  > type "hello canopy"
  ok type "hello canopy"  (152 ms, typed 12 chars)
  > click 976 233
  ok click 976 233  (216 ms, clicked 996,238)
  > wait 500
  ok wait 500  (505 ms, waited 500 ms)
  observe 1440x936 in 314 ms · app Google Chrome · changed=true
step 2/6
  > done Typed "hello canopy" into the field and submitted the form; page shows "Submitted: hello canopy".
done in 2 step(s) ...                      # 6.54 s wall time
```

### qwen3-vl-plus — 1 / 3 (the honest part)

| Task | Result |
|---|---|
| click the green button | PASS — `click 96 250`, event `run_click`, 3.34 s |
| type + submit | FAIL ×2 — same wrong coordinate `click 527 251` both times |

The weaker model clicked **527 251** twice — inside the left-hand card, not the text field. It
then typed and pressed Enter (nothing was focused), the page recorded nothing, and the model
still wrote `done ... submitted`. That is a model grounding error, not a loop bug: the loop
did exactly what the plan said. It is also a useful warning — **a weak vision model can
self-report success**, so verify outcomes and prefer the stronger model.

### Cost and latency notes

- One model round = 1 screenshot (1440×936 JPEG, ~150 KB) + 1 chat completion.
- Screenshot + metrics: 265–380 ms per look.
- A single click round on qwen4-max: 2.8–4.9 s wall. Two-step type+submit: 5.1–6.3 s.
- This is **not** Skydive's sub-second loop: a screenshot per round plus one LLM round trip is
  the ceiling for this architecture (see [design-notes.md](design-notes.md)).

## 6. MCP server

Drive `canopy mcp` over stdio with JSON-RPC 2.0:

```text
initialize       → serverInfo {name: canopy, version: 0.1.1}, protocol 2025-06-18
tools/list       → 9 tools: canopy_observe, canopy_act, canopy_run_task, canopy_task_status,
                   canopy_confirm, canopy_pending, canopy_stop, canopy_doctor, canopy_say
canopy_observe   → "Screenshot: 1440x936 px (display 1470x956 pt), took 265 ms." + image block
canopy_act       → {"commands":["click 10 10"],"policy":"dry_run"} → "DRY   click 10 10"
canopy_doctor    → 6-line report
```

Background task flow, against a local SSE mock provider:

```text
canopy_run_task   → "task t1 started in the background ..."
canopy_task_status → status done, summary "task complete", steps 1, log lines ...
```

Confirmation flow:

```text
canopy_run_task    (policy review; model asks to type "please delete my account")
canopy_task_status → status waiting_confirmation, confirmation.command = type "please delete my account"
canopy_confirm     {"approve": false} → "confirmation DENIED for: type ..."
canopy_task_status → status done, executed 0  (the denied action never ran)
```

## 7. Error paths and exit codes

| Case | Output | Exit code |
|---|---|---|
| empty goal | `canopy: empty goal` | 1 |
| missing API key (default endpoint) | `✗ model call failed: ... 401 ...` | 2 |
| bad API key (DashScope) | `✗ model call failed: ... 401 ...` | 2 |
| `max_steps` exhausted (dry run) | `✗ step budget exhausted after 1 steps without finishing` | 2 |
| successful fast path | `✓ fast path: scroll` | 0 |

| Cross-platform build | GitHub Actions ubuntu-latest + macos-latest | **pass** (both jobs, run 49704381640) |

- Both ubuntu-latest and macos-latest jobs **passed** for the v0.1.1 push
  (run [49704381640](https://github.com/WilShi/canopy/actions/runs/49704381640)).
- The ubuntu job proves the engine, CLI and MCP server build and test on non-macOS via the
  unsupported platform stub; the macOS job repeats the same checks natively.

## 9. Not verified (yet)

- `canopy talk` — recording path needs microphone permission; transcription was not exercised.
- Multi-display setups, other macOS versions, Intel Macs.
- Linux / Windows runtime behaviour (builds only; platform layer is a stub).
- Long-horizon tasks (10+ steps) and recovery from model hallucinated coordinates.
- Adversarial safety cases — the gate is a deterministic substring classifier, not a judge.

## Reproduce

```bash
# offline, no screen, no network
cargo test --workspace

# real macOS input, local sandbox page, Chrome app window
python3 scripts/sandbox/e2e.py --canopy ./target/release/canopy

# real vision loop (needs an OpenAI-compatible vision model)
export CANOPY_API_KEY=...
export CANOPY_BASE_URL=...
export CANOPY_MODEL=qwen4-max
canopy --policy auto --max-steps 6 run --show-stream "Type hello canopy into the text field and submit."
```


---

## 10. UI (added in 0.2.0)

`canopy ui` (the compact floating bar) and `canopy ui --dashboard` (the big page) were
smoke-tested on the same machine, same sandbox page.

| Check | Result |
|---|---|
| `canopy ui` starts the localhost server and spawns `canopy-bar` (560 pt, borderless, bottom-centre) | pass |
| Bar stays above Chrome after switching apps — `hidesOnDeactivate` bug found, fixed, re-tested | pass |
| Real CGEvent typing "scroll down" + Enter inside the bar → fast path, bar shows `✓ DONE` | pass |
| Risky goal → bar grows the amber strip with command, risk, Deny / Approve | pass |
| CGEvent click on **Approve** → state back to running, `confirm approved`, step 2 | pass |
| ⌃⌥Space global hotkey hides the bar and shows it again | pass |
| `POST /api/stop` → `cancelled` | pass |
| Dashboard (`--dashboard`): /api/state, /api/run, /api/confirm, /api/stop | pass |
| `canopy act` now observes first so screenshot-pixel coordinates map correctly | pass (found while clicking the bar) |
| `docs/assets/bar-{idle,done,confirm}.png`, `ui-{idle,done,confirm}.png` | from real runs |
| `cargo test --workspace` after UI | **49 pass** (31 core + 4 SSE + 6 MCP + 3 key-combo + 5 UI-state) |

Not separately exercised: the ▾ watch pane by real mouse click (rendering checked), the ⌘↵
keyboard-approve shortcut.

GitHub Actions [run 49716562433](https://github.com/WilShi/canopy/actions/runs/49716562433):\n`test (ubuntu-latest)` and `test (macos-latest)` both **success** (fmt, clippy, 49 tests).


---

## 11. UI usability pass (0.2.1)

After a live trial the user reported that the model did not know Canopy's own settings, and that
some interactions were awkward. This pass re-tested the bar with real CGEvent input on the
sandbox page and fixed what it found.

| Check | Result |
|---|---|
| Ask "怎么改模型和其他设置？" → **1 step, 0 actions**, answers with config path, 3 ways to change, env vars | pass |
| `scroll down` + Enter → done; then type the next goal **without clicking** → t2 `向下滚动` done | pass (was: focus lost) |
| `▾` opens the watch pane (screenshot + feed), toggles to `▴`; opening fires /api/observe (rev 4→5) | pass (was: stale screenshot) |
| One click on **Deny** while Chrome is frontmost → `confirm denied` | pass after fix (was swallowed → 2 clicks) |
| `Esc` denies a pending confirmation | pass (`confirm denied` → next step) |
| **■ Stop** cancels the waiting task → `cancelled` | pass |
| `⌃⌥Space` hide/show | pass (previous build; code unchanged) |
| Missing API key hint in the bar (`NO KEY`) | rendered, not exercised with a real missing key |
| `cargo test --workspace` | **50 pass** (32 core + 4 SSE + 6 MCP + 3 key-combo + 5 UI-state) |

Found and fixed in this pass:

- the model had no knowledge of Canopy itself → added `self_knowledge(cfg)` to the system prompt:
  current model/policy/config path, how to change settings, CLI, shortcuts, limits; it now replies
  `done ...` in 1 step with 0 actions instead of hunting for a non-existent settings window
- input lost keyboard focus after a task (it is disabled while busy) → refocus on completion
- first click on an inactive bar was swallowed (`WKWebView.acceptsFirstMouse` defaults to NO) →
  a `BarWebView` subclass now accepts the first mouse
- the watch pane showed a stale screenshot after fast-path tasks → opening it triggers /api/observe
- `▾` did not change to `▴` when open; no hint when no API key is set

GitHub Actions [run 49763122359](https://github.com/WilShi/canopy/actions/runs/49763122359):
`test (ubuntu-latest)` and `test (macos-latest)` both **success** (fmt, clippy, 50 tests).


---

## 12. Latency / configuration pass (0.2.2)

Measured against qwen4-max via DashScope, same screenshot and prompt.

| variant | total | first token | completion | reasoning tokens |
|---|---|---|---|---|
| default (thinking on / high) | 3.65 s | 3.01 s | 43 | 30 |
| `reasoning_effort=low` | 2.33 s | 1.65 s | 44 | 16 |
| `enable_thinking=false` | 2.10 s | 1.89 s | 4 | 0 |

Image tokens by screenshot width: 1440 → 1307 (prompt 1681) · 1024 → 674 (1048) · 720 → 332 (706).
`detail:low` did not change the image token count on this endpoint (still 1307).

End-to-end A/B on the sandbox page (2-step "type hello canopy and submit", screenshot 1024),
all three successful: **thinking auto 7 s · low 7 s · off 5 s**. The 1024 + low run took 2 steps
in 7 s and the page logged `typed hello canopy` + `submit`.

What changed:

- `model.thinking` (`auto | off | low | high | xhigh`, default `low`), sent as
  `reasoning_effort` / `enable_thinking`; `--thinking` flag and `CANOPY_THINKING` env
- `screenshot_width` default 1024 (was 1440); `--screenshot-width`, `CANOPY_SCREENSHOT_WIDTH`
- `model.max_tokens` default 512; `model.detail` now actually passed to `image_url` (was dead config)
- `self_knowledge = "auto"` — the About-Canopy block (~600 tokens) is only injected when the goal
  looks like a question about Canopy; `always` / `never` override it
- prompt: prefer 1–3 command lines per reply, short `done` summaries
- fast path: refresh/reload, new window, minimize, full screen
- new env overrides: CANOPY_THINKING, CANOPY_DETAIL, CANOPY_MAX_TOKENS, CANOPY_TEMPERATURE,
  CANOPY_TIMEOUT_SECS, CANOPY_HISTORY_STEPS, CANOPY_SELF_KNOWLEDGE
- new: [docs/configuration.md](configuration.md); 56 tests (38 core + 4 SSE + 6 MCP + 3 key-combo
  + 5 UI-state)

One real task was misdirected because the sandbox Chrome window did not stay frontmost (the
observation said `app DeepSeek Harness`): it clicked inside the harness window and typed
"hello canopy" there. It was re-run after re-activating Chrome (the successful run above). Not a
Canopy bug — a test-setup mistake — but recorded here for honesty.

GitHub Actions [run 49782704260](https://github.com/WilShi/canopy/actions/runs/49782704260):
`test (ubuntu-latest)` and `test (macos-latest)` both **success** (fmt, clippy, 56 tests).


---

## 13. Voice input + Freefall gap analysis (0.3.0)

Compared against the biggest open-source Skydive alternative, Freefall
(github.com/walidboulanouar/freefall, ~13k stars) — full analysis in
[docs/comparison.md](comparison.md). Main gap it exposed: voice input. Added:

- a 🎤 button in the bar and a ⌥⇧Space global hotkey → POST /api/voice → ffmpeg record
  (voice.seconds) → ASR → transcript fills the goal input (voice.auto_send runs it directly)
- two speech-to-text API shapes, configured by the [voice] block:
  - transcribe: OpenAI-compatible /audio/transcriptions (whisper-1, Groq, whisper.cpp …)
  - chat: audio-capable chat model via input_audio (Qwen3-ASR-Flash on DashScope:
    model qwen3-asr-flash; optional asr_options.language)
  - voice.api / language / seconds / auto_send / record_command + CANOPY_VOICE_* env vars
- /api/voice runs on its own worker thread — /api/state answered in 0.02 s during your

| Check | Result |
|---|---|
| voice chat path: say-generated wav → qwen3-asr-flash (DashScope) → "Hello, canopy. Please open." | pass |
| voice transcribe path: fake local /v1/audio/transcriptions → 200; multipart had model + language + audio/wav | pass |
| bar 🎤 button (Playwright on /bar) → goal field receives the transcript | pass |
| state polling during /api/voice | 0.02 s (not blocked) |
| voice config loaded via --config PATH | pass after fixing a dead --config flag |
| cargo test --workspace after voice | 57 pass |

Not exercised: real microphone capture through ffmpeg avfoundation (same pipeline as canopy talk;
the recording step itself was replaced by voice.record_command for the tests).

GitHub Actions [run 49792183627](https://github.com/WilShi/canopy/actions/runs/49792183627):
`test (ubuntu-latest)` and `test (macos-latest)` both **success** (fmt, clippy, 57 tests).


---

## 14. Cross-platform backends + provider/local-model presets (0.4.0)

| Check | Result |
|---|---|
| `cargo check --workspace --target x86_64-pc-windows-gnu` | pass |
| `cargo check --workspace --target x86_64-unknown-linux-gnu` (ring compiled with a zig-cc wrapper) | pass |
| `cargo clippy --workspace --target ... -- -D warnings` for both targets | pass |
| macOS: cargo fmt / clippy / test | pass (60 tests) |
| `canopy providers` lists 7 presets | pass |
| `CANOPY_CONFIG=/tmp/… canopy setup --provider ollama --model qwen3-vl:8b --yes` writes config.toml | pass (base_url http://localhost:11434/v1, api_key empty) |

Added: `linux.rs` (xdotool input; scrot/import/gnome-screenshot/grim capture; ImageMagick/ffmpeg
downscale; xdg-open; spd-say), `windows.rs` (PowerShell System.Drawing screenshot; user32
SetCursorPos/mouse_event/keybd_event; clipboard+SendKeys typing), shared image_dims helper
(PNG/JPEG headers), platform presets module + `canopy setup` / `canopy providers` commands.

Honest limits: neither Linux nor Windows backend has been exercised on a live desktop — they are
compile- and clippy-checked only. The floating bar stays macOS-only (AppKit). Linux is X11-first;
Wayland capture depends on grim/gnome-screenshot and xdotool does not work on Wayland input.

CI: [run 49795196011](https://github.com/WilShi/canopy/actions/runs/49795196011) — ubuntu-latest (fmt, clippy, 60 tests, Linux backend compiled natively, Windows cross-check via mingw-w64) and macos-latest both **success**. An earlier run 49794921994 failed only because the macOS runner had no mingw gcc for the Windows cross-check; the step moved to ubuntu. A first attempt also failed because `ring` needs a cross C compiler; installing `gcc-mingw-w64-x86-64` on ubuntu fixed it.


---

## 15. Accessibility tree + decision model + privacy (0.5.0)

| Check | Result |
|---|---|
| macOS JXA AX walk on DeepSeek Harness — 7 elements incl. AXWindow / AXButton / 中心坐标 | pass |
| Chrome main window selected (translation popup ignored), 8 elements | pass |
| `canopy --ax observe` prints ACCESSIBILITY ELEMENTS | pass (adds ~0.3 s on Electron, ~2.5 s on Chrome → default stays false) |
| sandbox E2E: `canopy --ax --policy auto --decider run "Click the Run sandbox check button on the page"` | 1 step: click 100 167 (mapped 144,240) → decider DONE → page log `run_click` ✓ |
| `app_notes` / `private_apps` matching + engine guard | unit tests pass |
| decider reply parsing (DONE / CONTINUE) | unit test passes |
| 62 tests (42 core + 4 SSE + 6 MCP + 5 platform + 5 UI-state); fmt / clippy | pass |

Note the JXA quirk: `p.windows()` returns JS proxies that return -1728 on property access;
indexing `p.windows[i]` works and is what the shipped script uses. Chrome only exposes web
content with its accessibility mode on; measurement above is with it off.

CI: [run 49805764035](https://github.com/WilShi/canopy/actions/runs/49805764035) — ubuntu-latest and macos-latest both **success** (fmt, clippy, 62 tests, Windows cross-check via mingw).


---

## 16. Settings page, Dock icon, new brand (0.6.0)

| Check | Result |
|---|---|
| GET /api/config → editable config (api_key_set flags, 7 provider presets) | pass |
| Playwright on /settings: fields filled (qwen4-max, max_steps 12, providers 8 options) | pass |
| change max_steps 12 → 13, click Save → toast "Saved to config.toml", /api/config max_steps = 13 | pass |
| config.toml written (max_steps = 13), all three api_key = "" → env key not leaked | pass |
| delete config.toml, restart → max_steps back to 12 (env config) | pass |
| POST /api/open-settings → {"ok":true,"url":...}; POST /api/quit → server process exits | pass |
| canopy-bar is a Foreground app (Dock icon); app menu: Settings…, Show Bar, Hide Bar, Quit Canopy | pass |
| new logo SVG in bar, dashboard, settings + ObjC NSImage menu-bar template icon + Dock icon | pass |
| 63 tests (43 core + 4 SSE + 6 MCP + 5 platform + 5 UI-state); fmt / clippy | pass |

Notes: the NSStatusItem exists but macOS parks it off-screen (x = -4447) because the menu bar is
full — hence the in-bar ⚙ / ⏻ buttons, Dock icon, app menu and ⌘Q. Setting a new API key via the
page writes it to config.toml; leaving the key field empty leaves the file's key untouched.

CI: [run 49810313430](https://github.com/WilShi/canopy/actions/runs/49810313430) — ubuntu-latest success (fmt, clippy, 63 tests, Windows cross-check via mingw). The macos-latest job sat queued ~20 min and was cancelled by GitHub without running; `gh run rerun 49810313430 --failed` then passed. v0.6.0 tag points at the CI-green commit 6b8c77b.


---

## 17. Speed pass: 720 default, JPEG capture, VAD voice, pointer interrupt (0.7.0)

| Check | Result |
|---|---|
| macOS capture: screencapture `-t jpeg` → sips (no Retina PNG) | yes; low load: jpeg path 0.65 s vs png 1.23 s; heavy load (46): 1.68 s vs 2.05 s |
| default `screenshot_width` 720 (was 1024) | observe prints 720×468; image tokens 674 → 332 |
| E2E at 720: sandbox click | `ok click 71 117 (328 ms, clicked 145,239)` → step 2 done ✓ |
| voice VAD: realtime 0.6 s tone + 4 s silence, max 6 s, silence_ms 1000 | stopped early (<4.5 s), wav valid — `cargo test vad_stops_recording_early_on_silence` ✓ |
| pointer FFI: `pointer_position()` | Some((1150,800)) via CoreGraphics (test passes) |
| pointer interrupt E2E | click step 1 → moved mouse with CGEventPost → next loop: `failed in 1 step(s): paused: the user moved the pointer` ✓ (exit 2) |
| pointer threshold unit test | 10 px no, 30/40 px yes ✓ |
| `scripts/bench.py` | runs (measured under load: fast path 15–168 ms, observe 2.5 s at load 46) |
| 66 tests (44 core + 4 SSE + 6 MCP + 6 platform + 6 UI-state) | pass |

Timing note: the machine was under heavy load (load average ~40–46) during this pass, so the
absolute ms numbers are noisy; relative comparisons (jpeg vs png, 720 vs 1024 token math) hold.


---

## 18. Bar corner halo fix (0.7.1)

Symptom: on a light background a faint grey **rectangular** halo showed outside the bar's rounded
card. Cause: the borderless NSPanel had `hasShadow = YES` (a rectangular window shadow for a
transparent window) and the CSS `box-shadow` was clipped at the 560 px window edge.

Fix: `panel.hasShadow = NO`; `#root` has 26/26/22 px padding and the window is 612 px wide, so the
card's own rounded CSS shadow fits inside the window. Verified on the light Settings window:
window-corner pixels equal the page background (250), no straight step at the window edge, shadow
follows the border radius.


---

## 19. UI language switch + voice replies (0.8.0)

- **Language**: new `ui_language` (`auto` / `en` / `zh`, default auto), `CANOPY_UI_LANGUAGE`.
  `assets/i18n.js` holds the EN→中文 dictionary + a DOM translator (text nodes, placeholder/title/aria-label)
  and `canopyT()` for JS-built strings. Settings → Interface language selector saves it.
  - Playwright: settings in zh (auto with `navigator.language = zh-CN`), switched to **English** via the
    selector → page became English, state/config = en, config.toml `ui_language = "en"`; switched to zh →
    "让 Canopy 做点什么…", "就绪/失败", "步骤 1 / 共 12", "查看了 1024×666", "屏幕已变化",
    "完成于 2 步", "1 个任务" all render.
  - En dash: dashboard policy "Auto" vs language "Auto" collision fixed by `Auto (system)`.
  - leaked-string scan in zh: only model ids, goals, command traces remain English.
- **Voice replies**: `voice.speak` was a dead field (default false) — wired it: default **true**;
  UI `finish_task` speaks the summary in a background thread (cancelled tasks silent), CLI
  `run`/`talk` speak too; Settings → Voice toggle added; `voice.speak` exposed in config JSON.
  Tests: SpeakSpy UnitTests (3) assert speak called with summary / silent when off.
  E2E: fast-path task "scroll down" → log `canopy: speaking result: fast path: scroll`; `say` path
  measured ~1.65 s (blocking, runs in background thread).
- **Audit finds fixed**: settings favicon old indigo #6366f1, dashboard favicon old 🌿 emoji,
  `macОS` Cyrillic-O typo.
- 69 tests (44 core + 4 SSE + 6 MCP + 6 platform + 9 UI-state); clippy clean.


---

## 20. Effect pass after MiniSkydive: history screenshots + reflection on (0.9.0)

- **History screenshots**: `HistoryStep.screenshot` now stores the screenshot the plan was
  based on; `build_messages(..., history_images)` attaches the last N (default `history_images=2`)
  to their RESULTS message annotated "the screen you saw before these actions". Older steps stay
  text-only; the current screenshot is still attached last. New unit test
  `recent_history_screenshots_are_attached_but_older_ones_are_not`.
  - E2E with `CANOPY_DEBUG_PROMPT=1` (decider off): step 2 prompt = "5 messages, 2 images";
    later steps show 3 images (2 history + current). ✓
- **Reflection (decider) on by default**: `decider.enabled` default false → true; `--decider` /
  `CANOPY_DECIDER_ENABLED=0` still overrides.
  - E2E sandbox (1024 px, decider on): step 1 `ok click 98 167 (clicked 141,240)` →
    `note: decider: DONE — The Run sandbox check button was clicked, showing clicks: 1.` →
    `done in 1 step(s)` (without the decider the same task took 2 steps). ✓
- **screenshot_width default back to 1024** (was 720 in 0.7.0): closer to MiniSkydive's 1280;
  720 remains available for speed. Click mapping at 1024 verified (98,167 → 141,240).
- **Prompt rules**: compare attached earlier screens with the current one; read where a click
  actually landed ("clicked 145,239") and do not repeat a click that did not change the screen.
- **Debug**: `CANOPY_DEBUG_PROMPT=1` prints `[prompt] step N: M messages, K images`.
- Note: two later E2E attempts were disturbed because the desktop switched to a Citrix (Windows)
  window while the run was in flight (the model correctly reported the screen no longer showed
  the sandbox); not a product failure. First E2E passed.
- 70 tests (45 core + 4 SSE + 6 MCP + 6 platform + 9 UI-state); clippy clean.


---

## 21. Usability pass: streaming voice, auto-send, persistent history (0.10.0)

- **Streaming voice**: `voice::listen_streaming` — ffmpeg raw PCM (stdout) → 100 ms chunks →
  energy VAD (-42 dBFS) → partial ASR every ~300 ms → `on_partial` → final transcript after
  `silence_ms` / `voice.seconds`. State snapshot has `voice.partial`; the bar writes the partial
  into the `#goal` input while recording and shows it in the sub line.
  - E2E with `CANOPY_VOICE_INPUT_FILE=/tmp/canopy_voice_test.wav` (2.56 s speech from `say`):
    partials at 0.5 s "Please click." → 1.2 s "Please click the green run." → 2.2 s
    "Please click the green run sandbox check." → final "Please click the green run sandbox check
    button." ✓
  - unit tests: WAV header, RMS dBFS levels.
- **auto_send default true**: voice transcript now runs immediately (voice → action).
- **Persistent history**: `history.jsonl` next to config.toml; `finish_task` appends;
  `UiState::restore_history` on UI start; `canopy history` CLI; dedupe by id.
  - E2E: fast-path task → history.jsonl line -> restart UI -> tasks t1/t2 restored ✓.
  - Bug found & fixed: unit tests called finish_task → wrote "g" records to the real history
    file (and concurrent writes interleaved). Fixed with `cfg!(test)` guard + write mutex;
    file cleaned; dedupe keeps last record per id.
  - `canopy history --limit 5` prints id/time/status/goal/summary ✓.
- **Prompt**: questions/chat answered with `done <answer>` without clicking.
- 73 tests (47 core + 4 SSE + 6 MCP + 6 platform + 10 UI-state); clippy clean.


---

## 22. Parity pass: shell, highlight, context budget, screen watch, Keychain (0.11.0)

- **shell**: `Command::Shell { cmd }` (shell/bash/sh), parser + policy Sensitive + executor in
  all 3 platforms (`canopy-platform/src/shell.rs`, 20 s timeout, stdout/stderr captured, 1200-char
  truncation). Tests: parse, policy (review asks, auto runs, dry_run no), executor (echo, exit 3,
  timeout).
  E2E: `canopy --policy auto act 'shell "echo hi from canopy; pwd"'` → `exit 0 · hi from canopy`.
- **highlight**: `Command::Highlight { x, y, text }` (highlight/point). New ObjC helper
  `crates/canopy-ui/native/canopy-overlay.m` → `target/release/canopy-overlay` (built by
  build_bar.sh); macOS spawns it (CANOPY_OVERLAY_BIN / sibling / target/release lookup), the
  window is click-through and auto-closes after 1.6 s. Verified on screen: ring + label
  "test label" at (400,300); blue-pixel count rose 5379→5534 then back.
- **context budget**: `context_budget_tokens` default 60 000 (env CANOPY_CONTEXT_BUDGET),
  `trim_history` drops oldest steps until estimated (text chars/4 + 700/image) fits;
  `history_steps` 30, `history_images` 3; Settings field added; unit test.
- **screen watch**: `watch_interval_ms` (0=off) + `watch_instruction`; `UiState::start_watcher`
  thread (called from cmd_ui), `is_busy` check, 15 s trigger cooldown; settings fields.
- **Keychain**: `canopy-core/src/keychain.rs` (security add/find/delete), Config::load fallback
  for model/voice/decider, Settings saves go to Keychain and are cleared from config.toml;
  round-trip test when available. Manual: `security add-generic-password …` round trip ✓.
- **history --search**: `canopy history --search scroll` filters goal/summary.
- 81 tests (52 core + 4 SSE + 6 MCP + 9 platform + 10 UI-state); clippy clean (3 targets).


---

## 23. Final pass: early action, MCP HTTP, SKILL.md, Canopy.app + DMG (0.12.0)

- **Early action on partial voice**: `UiState::try_early_voice_action(partial)` routes the partial
  through `IntentRouter` and only fires when every command passes `Gate::decide(...).execute`
  under the current policy (review + fast path). It calls `start_task(partial)` immediately, stores
  `voice.early`; `/api/voice` returns `early`, and the bar skips auto_send when the final
  transcript equals the early one. Tests: fires in review (scroll down → done fast path), does NOT
  fire in dry_run.
- **MCP over HTTP**: `canopy-mcp/src/http.rs` — tiny_http POST /mcp JSON-RPC (single or batch),
  202 for notifications, optional `Authorization: Bearer` (401 + WWW-Authenticate), GET health
  card. CLI: `canopy mcp --http 8797 --token …` (`CANOPY_MCP_TOKEN`).
  E2E: health JSON; no-token → 401; initialize → serverInfo canopy/0.11.0 + tools capability;
  tools/list → 9 tools; notification → 202.
- **SKILL.md + plugin**: `plugin/canopy-computer-use/SKILL.md` (frontmatter + tools + workflow +
  safety + grammar), `mcp_config.json`, `plugin/install_plugin.sh claude|codex|all`.
- **Canopy.app + DMG**: `scripts/package_app.sh` → `dist/Canopy.app` (Canopy launcher, canopy-cli,
  canopy-bar, canopy-overlay, AppIcon.icns, Info.plist LSUIElement, ad-hoc codesign) and
  `dist/Canopy-0.11.0-macOS-arm64.dmg`. The icon was rendered from the ink logo via headless
  Chrome (transparent corners) → iconutil. E2E: `open dist/Canopy.app` → canopy-cli listening on
  a free port (52646), bar spawned, state 0.11.0; after storing the key in Keychain, relaunch →
  api_key_set true. Bar stayed alive.
  - found + fixed: case-insensitive FS collision (launcher `Canopy` overwrote `canopy` binary) →
    binary renamed `canopy-cli`.
- **logo.svg fix**: docs/assets/logo.svg was still the old blue/purple gradient (last touched in
  0.6.0 but not updated) → replaced with the current ink+sky-blue mark.
- 83 tests (52 core + 4 SSE + 6 MCP + 9 platform + 12 UI-state); clippy clean 3 targets.


---

## 24. Re-verification pass (2026-12-17 evening, after 0.12.0)

Prompted by "has everything been verified?". Filled the gaps that were unit-test-only:

- **screen watch, live preview**: watch off → screen.rev stays 1; `watch_interval_ms=500` →
  rev 1→4→8 over 6 s with no manual /api/observe; back to 0 → rev 9 then stops.
- **screen watch, auto task**: `watch_instruction = "say watch trigger works"` + interval 500 →
  a natural screen change (rev 11) started t3 → done, `fast path: say`. Reset to 0/"" after.
- **early action on partial voice**: `say` → /tmp/vcopy.wav → `CANOPY_VOICE_INPUT_FILE` →
  POST /api/voice → `text "Copy."`, `early "Copy."` in ~1 s → t4 goal `Copy.` done,
  `fast path: copy` (clipboard saved and restored).
- **Keychain settings save**: POST /api/config `{model:{api_key:…}}` → response
  config.model.api_key_set true; config.toml `api_key = ""`, grep for the raw key = 0 hits;
  `security find-generic-password -s canopy -a model -w` still returns it; state api_key_set true.
- **DMG**: hdiutil attach → Applications + Canopy.app; PlistBuddy
  CFBundleShortVersionString = 0.12.0; detach ok.
- **real model loop after 0.12**: `canopy run --policy dry_run --max-steps 1` with qwen4-max →
  1 step, 1 image, done summary (described the screen) — prompt/budget changes still work.
- **plugin install**: `bash -n plugin/install_plugin.sh` ok; HOME=/tmp/fakehome-plugin
  install claude → SKILL.md + mcp_config.json copied.
- **cold start**: after quitting, `open dist/Canopy.app` → ui 0.12.0 idle, api_key_set true
  (from Keychain), bar on a random port.
- Still not verified (see §9): real microphone capture path (avfoundation permission),
  Windows/Linux runtime, multi-display / Intel / other macOS versions, long-horizon 10+ step
  tasks, adversarial safety cases.


---

## 25. Install + Dock-quit fix (0.12.1)

- Installed `dist/Canopy.app` → `/Applications/Canopy.app` (ditto), `open` → ui 0.12.0 on a
  random port, bar spawned, api_key_set true; `canopy doctor` all OK (screen, accessibility,
  say, display, ffmpeg, key set).
- Fix: quitting the bar via Dock → Quit (a Quit AppleEvent — previously left `canopy-cli`
  running) now POSTs `/api/quit` in `applicationWillTerminate:`, so the server stops too.
  Verified: `osascript -e 'tell application "canopy-bar" to quit'` → both processes gone.


---

## 26. First-run UX: Edit menu, permission onboarding, auto default, stable signing (0.13.0)

- **Input box beep / ⌘A ⌘C**: the WKWebView had no Edit menu, so AppKit had no key
  equivalents → NSBeep. Added an Edit menu (Undo/Redo/Cut/Copy/Paste/Select All) to the main
  menu in canopy-bar.m. Verified via System Events: ⌘V inserts clipboard text in the bar input,
  ⌘A selects it, ⌘C copies it (sentinel clipboard: SENTINEL-123 → hello select all). Menu bar
  now shows "Canopy Edit".
- **Permission probes**: canopy-platform::permissions::status() = CGPreflightScreenCaptureAccess +
  AXIsProcessTrusted (FFI); GET /api/permissions; POST /api/permissions/open opens the right
  x-apple.systempreferences pane; snapshot has permissions {screen_recording, accessibility,
  all_ok}. canopy doctor now uses the preflight (screencapture exits 0 with wallpaper-only
  output when permission is missing, so file size was a misleading probe).
- **Bar onboarding**: when permissions are missing the bar renders a 「⚠ 首次设置」 panel with
  屏幕录制 / 辅助功能 rows (✓/✗ + 打开设置), polled every 400ms; pressing Run is intercepted
  and opens the missing pane. Seen in screenshots after re-install.
- **Default policy** review → auto (README/docs updated; config set via POST /api/config).
- **Stable signing**: package_app.sh signs inside-out (canopy-cli, canopy-bar, canopy-overlay,
  bundle) with --identifier com.wilshi.canopy --requirements '=designated => identifier
  "com.wilshi.canopy"'. codesign --verify --deep --strict passes; requirement is identifier-only
  (was cdhash-only) so TCC grants survive rebuilds.
  After the re-install the old grants no longer match (expected): /api/permissions reports
  screen_recording false / accessibility false; System Settings shows the switches ON but the
  code requirement differs (tccd: Failed to match existing code requirement). The onboarding
  walk-through re-grants: toggling triggers the 隐私与安全性 auth sheet (Touch ID / password).
  PENDING: user authenticates → verify /api/permissions all_ok.
- 85 tests (52 core + 4 SSE + 6 MCP + 11 platform + 12 UI-state), clippy clean.
