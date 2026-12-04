---
cohort: cli
bump: minor
---
Card data now comes from the published @johto-ai/tcg-data snapshot (pokemon-tcg-client) instead of @johto-ai/card-data. @johto-ai/cli depends on it, so `npm update -g @johto-ai/cli` updates card data; `johto doctor` and `johto sync-data` report the snapshot version and source commit. Adds TCG Live / RK9 decklist import and the deck-coach prompt from the MCP server. The installer, Docker image and from-source runs use the same snapshot, and the installer repoints an existing config away from the retired card-data database.
