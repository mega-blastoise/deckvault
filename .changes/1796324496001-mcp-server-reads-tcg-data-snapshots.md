---
cohort: mcpServer
bump: minor
---
The MCP server reads @johto-ai/tcg-data snapshots (schema v1) and checks the snapshot identity on open; it rejects the old pokemon_cards database with a clear error. Adds the import_decklist tool (TCG Live and RK9 lists) and the deck-coach prompt.
