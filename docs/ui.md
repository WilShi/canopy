# The Canopy interface

There are two faces to the UI:

| | |
|---|---|
| **`canopy ui`** (default) | a **560 pt floating bar** at the bottom of the screen — the Skydive-like small surface |
| **`canopy ui --dashboard`** | the full page (live screen, activity feed, stats, history) in a Chrome app window |

Both talk to the same localhost HTTP server and the same `Engine`. Nothing leaves the machine
except the screenshots your configured model endpoint already receives.

## The compact bar (default)

`canopy ui` opens the native floating bar and nothing else: no dashboard, no browser tab, no
window chrome. It sits at the bottom centre of the screen, stays out of your way, and is one
`⌃⌥Space` away.

![idle](assets/bar-idle.png)

### State machine in the bar

| State | What the bar shows |
|---|---|
| **Ready** | one line: logo + goal input + status + ⚙ / ⏻ / 🎤 / ▾ + black **Run** pill |
| **Working…** | a second line: `STEP 1 / 12 · › click 763 234` (last action); `■` stop; `▾` watch pane |
| **Needs your OK** | an amber strip: `⚠ NEEDS YOUR OK · DANGEROUS`, the exact command, its reason, **Deny** / **Approve** |
| **Done / Failed / Stopped** | a summary line (`✓ DONE  fast path: scroll` …) |

![needs your OK](assets/bar-confirm.png)

![after a run](assets/bar-done.png)

### Keys and controls

| Action | How |
|---|---|
| Show / hide the bar | **⌃⌥Space**, the Dock icon, or the menu-bar item → *Show Canopy* |
| Voice input | the **🎤** button in the bar, or **⌥⇧Space** — records one clip, transcribes it with your `voice` ASR model, fills the goal box |
| Run a goal | type, then **Run** (or ↵) |
| Stop a running task | **■**, or `Esc` |
| Answer a confirmation | **Approve** / **Deny**, `⌘↵` / `Esc` |
| Watch what it is doing | the **▾** button unfolds a 210 pt screenshot + the event feed inside the bar |
| Quit Canopy | **⏻** in the bar, **⌘Q**, or the Dock icon menu → *Quit Canopy* — stops the bar **and** the UI server |
| Settings | **⚙** in the bar (opens `/settings` in a chromeless Chrome app window), or the Dock menu → *Settings…* (⌘,) |
| Policy | the flag you started with: `canopy ui --policy review\|auto\|dry_run` (default `review`) |

The bar is a borderless, always-on-top `NSPanel` hosting a `WKWebView` on `/bar`; it grows
upward as its content grows (the page posts its height), does not steal focus when you click
it, can be dragged by its background, and stays visible when other apps are active
(`hidesOnDeactivate = NO` — otherwise a panel disappears the moment you switch apps).
An `NSStatusItem` (template icon of the canopy mark) sits in the menu bar — macOS may hide it when the bar is full — and a Carbon global hotkey handles `⌃⌥Space`. The app also has a Dock icon and an app menu (see below).

### Voice input

The 🎤 button (and ⌥⇧Space) calls `/api/voice`: the server records one clip with `ffmpeg` and
transcribes it through the configured ASR model — either an OpenAI-compatible
`/audio/transcriptions` endpoint (`voice.api = "transcribe"`) or an audio-capable chat model
with `input_audio` (`voice.api = "chat"`, e.g. Qwen3-ASR-Flash). The transcript lands in the goal
box; `voice.auto_send = true` runs it directly. Recording runs on its own thread so `/api/state`
polling keeps working. See `docs/configuration.md` → Speech-to-text providers.

### Asking Canopy about itself

The system prompt includes an `About Canopy` block with the current settings (model, policy,
config file path), how to change them (CLI flag > env > config.toml), the command list, the UI
shortcuts and the limits. "How do I change the model?" is therefore answered directly
(1 step, 0 actions) instead of the model hunting for a settings window — there is none.

When no API key is configured, the idle bar shows a `NO KEY` hint with the command to fix it.

### Building the bar

```bash
bash scripts/build_bar.sh     # clang -framework Cocoa -framework WebKit -framework Carbon
```

It produces `target/release/canopy-bar` (and copies it next to an installed `canopy` if there
is one). `canopy ui` looks for `canopy-bar` next to itself, in `target/release/`, or
`$CANOPY_BAR_BIN`. If it is missing, it falls back to the dashboard window and prints how to
build it.

The helper is ~76 KB of Objective-C. No Swift toolchain, no Electron, no bundle, no signing.

## The dashboard (optional)

`canopy ui --dashboard` (or just open the URL printed by `canopy ui --no-open`) is the full
page in a Chrome app window — useful for debugging a run, reading the whole activity feed, or
showing the live screen at size.

| Idle | After a run | A risky action is waiting |
|---|---|---|
| ![idle](assets/ui-idle.png) | ![done](assets/ui-done.png) | ![confirm](assets/ui-confirm.png) |

**Left column**

- **NEW MISSION** — a goal box (⌘↵ to run), example chips, the policy switch
  (`Review` / `Auto` / `Dry run`), **Run** and **Stop**.
- **Confirmation card** — appears only when the gate holds an action: the exact command,
  its risk level and reason, with **Deny** / **Approve**.
- **ACTIVITY** — the live event feed: goal, then for each round a `STEP n` divider, the
  command lines the model wrote, their results, observations and the final verdict.

**Right column**

- **LIVE SCREEN** — the latest screenshot, with a green ring on the last action point and a
  caption: frontmost app, whether the screen changed, how long the look took. ⟳ takes a fresh
  screenshot without a task.
- **Stats** — `STEP n / max`, number of actions, elapsed time.
- **RECENT** — the last 10 tasks; click one to view its activity feed.

## API (same for both)

| Endpoint | Purpose |
|---|---|
| `GET /` | the dashboard single-page app |
| `GET /bar` | the compact-bar single-page app |
| `GET /api/state` | JSON snapshot: status, screen meta, tasks with events, pending confirm |
| `GET /api/screen.jpg` | latest screenshot (JPEG) |
| `POST /api/run` | `{goal, policy?, max_steps?}` → task id |
| `POST /api/confirm` | `{approve: bool}` → answer the pending confirmation |
| `POST /api/stop` | cancel the running task |
| `POST /api/observe` | take a screenshot without starting a task |

The dashboard polls `/api/state` every 450 ms; the bar every 400 ms.

## Privacy

- The HTTP server binds to **127.0.0.1** only; every page is embedded in the binary
  (no external CSS/JS/fonts, favicon is a data URI).
- Screenshots stay in memory in the `canopy ui` process; they are only served to the local
  pages and only sent to the model endpoint you configured.
- The dashboard's Chrome app window uses a separate profile (`…/canopy/ui-profile`).
- The floating bar is a system WebKit view; no Chrome profile involved.
- No telemetry.

## Limits

- The floating bar shows one line of progress; the full feed / screenshot is one click away in
  the ▾ watch pane, or in `--dashboard`.
- No on-screen click annotation outside the bar yet (the dashboard's LIVE SCREEN has a ring).
- No microphone button in the bar (voice is the CLI's `canopy talk` for now).
- Chrome is used for the dashboard app window when present; otherwise the default browser opens.
- The bar and the server are separate processes: quitting the bar leaves `canopy ui` running
  (Ctrl-C in its terminal stops both).


## Settings page

`/settings` is a self-contained warm-paper page served by the same localhost server (it can open as a chromeless Chrome app window). The ⚙ button in the
bar (or the Settings link on the dashboard) opens it in your browser. Fields cover the model and
provider presets, voice/ASR, policy and step budget, accessibility tree, decision model, and
privacy / app notes. `Save changes` posts to `POST /api/config`; the server patches
`config.toml` and the in-memory config (no restart, takes effect on the next task). API keys are
never sent back to the page — only a "set / not set" flag — and environment-sourced keys are not
copied into the file when other fields are saved.

## Dock icon and menus

`canopy-bar` runs as a regular (Dock-visible) app with a gradient Canopy icon. Its app menu has
Settings… (⌘,), Show Bar, Hide Bar and Quit Canopy (⌘Q); clicking the Dock icon reopens the bar.
The NSStatusItem menu-bar item still exists (template icon), but macOS hides menu-bar extras when
the bar is full, so the Dock icon, ⚙ / ⏻ buttons and ⌃⌥Space are the dependable entry points. If the
UI server disappears, the bar quits itself after ~5 s.
