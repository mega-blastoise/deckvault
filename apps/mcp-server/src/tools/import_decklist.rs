use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::domains::db::Database;
use crate::domains::deck::validate_deck;
use crate::domains::decklist::{deck_to_toml, import_decklist};
use crate::protocol::mcp::{CallToolResult, Content};
use crate::registry::tool::{Tool, ToolAnnotations, ToolError};

pub struct ImportDecklistTool {
    db: Arc<Database>,
}

impl ImportDecklistTool {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }
}

#[async_trait]
impl Tool for ImportDecklistTool {
    fn name(&self) -> &str {
        "import_decklist"
    }

    fn description(&self) -> &str {
        "Import a pasted decklist (Pokémon TCG Live export or RK9 list). Resolves every \
         line to a card ID: exact printing from set code + number when given (shared codes \
         like 30C are disambiguated by name), otherwise the newest Standard-legal printing \
         by name. No line is dropped: unparsed or unknown lines are returned with a \
         `problem`. Returns per-line resolution, the resolved deck (usable as the inline \
         `deck` argument of other tools), a Standard validation report, and johto TOML."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["decklist"],
            "properties": {
                "decklist": {
                    "type": "string",
                    "description": "The pasted list text, including section headers"
                },
                "name": {
                    "type": "string",
                    "description": "Deck name to use in the result (default: 'Imported deck')"
                }
            }
        })
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::READ_ONLY_LOCAL
    }

    async fn execute(&self, arguments: Value) -> Result<CallToolResult, ToolError> {
        let text = arguments
            .get("decklist")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::InvalidArguments("decklist is required".to_string()))?;
        let name = arguments.get("name").and_then(|v| v.as_str());

        let imported = import_decklist(&self.db, text, name);
        let validation = validate_deck(&imported.deck, &self.db);
        let toml = deck_to_toml(&imported.deck, &self.db);

        let body = json!({
            "unresolvedLines": imported.unresolved_lines,
            "totalCards": imported.total_cards,
            "lines": imported.lines,
            "deck": imported.deck,
            "validation": validation,
            "toml": toml,
        });
        Ok(CallToolResult {
            content: vec![Content::Text { text: serde_json::to_string_pretty(&body)? }],
            is_error: Some(false),
        })
    }
}
