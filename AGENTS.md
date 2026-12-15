# Notes for coding agents

## Keep the docs with the code

A change a player can notice (controls, keyboard, gamepad or wheel bindings, the HUD,
setups, options, the drawer) updates the docs in the same change, not afterwards:

- `docs/manual.md`, the player's guide. It covers what the in-game help has no room for
  (how a control behaves, thresholds, defaults, where a setting lives), not the key list
  again.
- `crates/m7-app/src/help.rs`, the in-game help card, when a key or button is added,
  moved or removed.
- `docs/developing.md` for changes a developer sees: command-line options, tools and
  scripts, the MCP server's tools.
