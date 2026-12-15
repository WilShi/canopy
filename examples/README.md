# Examples

## Wire Canopy into an MCP client

```json
{
  "mcpServers": {
    "canopy": {
      "command": "/Users/you/.cargo/bin/canopy",
      "args": ["mcp"],
      "env": {
        "CANOPY_API_KEY": "sk-...",
        "CANOPY_MODEL": "gpt-5.2"
      }
    }
  }
}
```

Claude Code: `claude mcp add canopy -- canopy mcp`

Then a typical exchange:

```text
→ canopy_observe {}
← Screenshot: 1440x936 px ... Frontmost app: Safari   (+ image content block)

→ canopy_run_task {"goal": "in the open Safari window, scroll down and tell me the price of the second product", "policy": "review"}
← task t1 started in the background ...

→ canopy_task_status {"task_id": "t1", "wait_seconds": 30}
← {"status": "waiting_confirmation", "confirmation": {"command": "key enter", ...}, ...}

→ canopy_confirm {"approve": true}
← confirmation APPROVED for: key enter

→ canopy_task_status {"task_id": "t1", "wait_seconds": 30}
← {"status": "done", "summary": "the second product is $29", ...}
```

## Common commands

```bash
canopy observe --out screen.jpg          # look, save the image
canopy act "scroll down" "click 800 400" # explicit commands (default policy: review)
canopy act --policy dry_run "key cmd+q"   # plan only
canopy run "open Notes and create a note called Groceries" --policy review
canopy mcp                                # stdio MCP server
```
