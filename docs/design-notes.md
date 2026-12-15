# Design notes — what the other clones did, and what Canopy borrowed

Written 2026-12-16, two days after OpenAI's Skydive launch (2026-12-14). I read
the READMEs and engineering notes of the open-source projects that appeared in
the first 48 hours, then wrote Canopy in Rust.

## The field, as of 2026-12-15

| Project | Stack | Notable idea |
|---|---|---|
| [Freefall](https://github.com/walidboulanouar/freefall) | Swift app + Python brain | planner writes one command per line, a *decision model* answers quick yes/no questions, safety gate overlaps with streaming |
| [localdive](https://github.com/EschatiaLabs/localdive) | Python, local models | decision model chooses among a short action list by reading first-token logprobs; accessibility boxes before vision |
| [Opensky](https://github.com/saadkamal/opensky) | Electron, cross-platform | measured latency honestly: scroll in ~266 ms with zero screenshots and zero model calls; Gemini Live screen checks ~1 fps |
| [OpenSky](https://github.com/icodehq/opensky) | Electron UI + Go sidecar | JSON-RPC sidecar runtime, policy/approvals, run journal |

## What Canopy copied

1. **Route first, plan second.** The biggest latency win in Opensky is not a
   model: it's `IntentRouter` answering `scroll down`, `copy`, `open Safari`
   from a local phrase list. Canopy has the same, bilingual, in `intent.rs`.
   Anything that needs to look at the screen falls through to the model.
2. **Line-oriented plans.** A command grammar small enough to parse from a
   streamed response is what lets the first action run before the response
   ends. Canopy's `command.rs` also strips code fences so fence-wrapped plans
   still execute.
3. **A deterministic gate in front of every action.** Every project has one
   (rules → confirm → execute). `policy.rs` classifies `type` text and `key`
   combos; review mode blocks on an approver; MCP answers those via
   `canopy_pending`/`canopy_confirm`.
4. **Per-step screen-change feedback.** Observe, hash, compare, tell the model
   whether its action did anything next time round.
5. **A "done" terminal command**, so the loop has a clean success condition
   rather than "model stopped writing".
6. **MCP as the integration seam.** Freefall and localdive both ship an MCP
   server so a host agent can call the reflex layer. Canopy is MCP-native.

## What Canopy does differently

- **Rust, one binary.** No Electron shell, no Python venv, no Swift app build.
  `cargo build --release` gives one `canopy` executable (`~4 MB`).
- **Headless by default.** The whole product is a CLI plus a stdio MCP server.
  There is no overlay window, no dock icon, no menu bar app (yet).
- **Engine is platform-free.** The `Platform` trait lets `cargo test` cover the
  full loop against a scripted platform and an SSE mock. On non-macOS the
  workspace still builds.
- **Conservative default.** `review` is the default policy; `dry_run` exists;
  `--policy auto` must be asked for.
- **Bilingual fast path** — English and Chinese phrases both route locally.

## What is still missing (honest list)

- No continuous video or realtime audio: that channel is not available from
  public APIs. Latency is a screenshot per round plus one LLM round trip.
- No global hotkey / interrupt-on-mouse-move yet. Cancellation is `canopy_stop`
  (MCP) or Ctrl-C (CLI) checked between steps, not a true preemption.
- Voice uses a Whisper-compatible HTTP endpoint, not a local model.
- Accessibility summary is optional and shallow (frontmost window title), not
  a full AX tree.
- macOS only. The platform crate has an unsupported stub for Linux/Windows.
- No screen overlay: no "I am about to click here" drawing.
