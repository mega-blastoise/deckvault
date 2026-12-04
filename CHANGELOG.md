# Changelog

All notable changes to the `@johto-ai/*` packages will be documented in this file.

This changelog is updated automatically by `bun scripts/changes.ts release`.

---

## @johto-ai/mcp-server v0.1.0 (2026-05-18)

- First release of @johto-ai/mcp-server — MCP server binary exposing Pokemon TCG data and deck analysis tools to the johto CLI.

## @johto-ai/card-data v0.1.0 (2026-05-18)

- First release of @johto-ai/card-data — prebuilt SQLite database containing Pokemon TCG card and set data for use by the johto CLI.

## @johto-ai/cli v0.1.0 (2026-05-18)

- First release of @johto-ai/cli — competitive Pokemon TCG deck refinement CLI with Anthropic agent loop and MCP server integration.

## cli v0.2.0 (2026-12-04)

- Card data now comes from the published @johto-ai/tcg-data snapshot (pokemon-tcg-client) instead of @johto-ai/card-data. @johto-ai/cli depends on it, so `npm update -g @johto-ai/cli` updates card data; `johto doctor` and `johto sync-data` report the snapshot version and source commit. Adds TCG Live / RK9 decklist import and the deck-coach prompt from the MCP server. The installer, Docker image and from-source runs use the same snapshot, and the installer repoints an existing config away from the retired card-data database.

## mcpServer v0.2.0 (2026-12-04)

- The MCP server reads @johto-ai/tcg-data snapshots (schema v1) and checks the snapshot identity on open; it rejects the old pokemon_cards database with a clear error. Adds the import_decklist tool (TCG Live and RK9 lists) and the deck-coach prompt.

## internal (2026-12-04)

- Release workflow: restore the executable bit on built binaries (lost in artifact transit) so GitHub Release tarballs run after a curl install, skip npm versions that are already published so a failed release can be rerun through Docker and the GitHub Release, and upload to an existing GitHub Release instead of failing. The installer also marks the binaries executable.
