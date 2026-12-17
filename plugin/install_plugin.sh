#!/usr/bin/env bash
# Install the Canopy computer-use skill for a supported agent harness.
# usage: plugin/install_plugin.sh [claude|codex|all]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WHAT="${1:-claude}"
install_one() {
  local dest="$1"
  mkdir -p "$dest"
  cp "$ROOT/plugin/canopy-computer-use/SKILL.md" "$dest/SKILL.md"
  cp "$ROOT/plugin/canopy-computer-use/mcp_config.json" "$dest/mcp_config.json"
  echo "installed skill -> $dest"
}
case "$WHAT" in
  claude) install_one "$HOME/.claude/skills/canopy-computer-use" ;;
  codex)  install_one "$HOME/.codex/skills/canopy-computer-use" ;;
  all)    install_one "$HOME/.claude/skills/canopy-computer-use"; install_one "$HOME/.codex/skills/canopy-computer-use" ;;
  *) echo "usage: $0 [claude|codex|all]" >&2; exit 2 ;;
esac
echo
echo "Then register the MCP server:  claude mcp add canopy -- canopy mcp"
echo "or add to your MCP JSON:       { \"mcpServers\": { \"canopy\": { \"command\": \"canopy\", \"args\": [\"mcp\"] } } }"
