---
name: canopy-computer-use
description: Drive the user's macOS desktop through Canopy's MCP server — look at the screen, click/type/scroll/run shell, run a goal in the background, and confirm risky actions. Use this whenever a task needs GUI interaction on a Mac (browsing, edits in an app, reading the screen, "click this for me").
---

# Canopy computer use (MCP)

Canopy is a local macOS computer-use engine. You plan; Canopy looks at pixels and presses keys.
It is an MCP server (stdio or HTTP) with 9 tools.

## Connect

stdio (Claude Code / Codex / Cursor / DeepSeek Harness):

```bash
claude mcp add canopy -- /path/to/canopy mcp
```

```json
{ "mcpServers": { "canopy": { "command": "/path/to/canopy", "args": ["mcp"] } } }
```

HTTP (streamable JSON-RPC, optional bearer token):

```bash
canopy mcp --http 8797 --token $CANOPY_MCP_TOKEN
curl -X POST http://127.0.0.1:8797/mcp -H 'Authorization: Bearer $CANOPY_MCP_TOKEN' \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
```

## Tools

| Tool | Use |
|---|---|
| `canopy_observe` | Screenshot + size + frontmost app (image block). Always look first. |
| `canopy_act` | Run explicit command lines through the gate (click/type/key/scroll/shell/highlight ...). |
| `canopy_run_task` | Hand it a natural-language goal; runs in the background; returns a task id. |
| `canopy_task_status` | Task log, summary, pending confirmation; may wait. |
| `canopy_confirm` | Approve / deny the pending risky action. |
| `canopy_pending` | What confirmation is waiting? |
| `canopy_stop` | Cancel the running task. |
| `canopy_doctor` | Permission / environment report. |
| `canopy_say` | Speak text with the system voice. |

## Workflow

1. `canopy_observe` — read the screenshot (pixel coordinates match the attached image).
2. For a single step: `canopy_act { "commands": ["click 512 318"] }`; for a multi-step goal:
   `canopy_run_task { "goal": "..." }` then poll `canopy_task_status`.
3. If a call returns ASK (review mode): `canopy_pending` → decide → `canopy_confirm`.
4. `canopy_stop` if the user takes over.

## Command grammar (for canopy_act)

`click X Y [left|right|middle]`, `double_click X Y`, `move X Y`, `drag X1 Y1 X2 Y2`,
`scroll down|up|left|right [amount]`, `type "text"`, `key cmd+space`, `wait 500ms`,
`open_app Safari`, `open_url https://...`, `say "text"`, `shell "ls -la"`,
`highlight X Y "label"`, `done <summary>`, `fail <reason>`.

## Safety

- Respect the gate: in `review` mode risky actions wait for `canopy_confirm`; never loop on ASK.
- Don't read password fields; never use shell for destructive commands without the user's consent.
- Prefer `dry_run` when exploring; a screenshot can be stale — observe again after acting.
