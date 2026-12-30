use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::domains::db::Database;
use crate::domains::deck::{
    deck_from_arguments, deck_input_schema_properties, EnrichedDeck, EnrichedDeckCard,
};
use crate::protocol::mcp::{CallToolResult, Content};
use crate::registry::tool::{Tool, ToolAnnotations, ToolError};

pub struct LoadDeckTool {
    db: Arc<Database>,
}

impl LoadDeckTool {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }
}

#[async_trait]
impl Tool for LoadDeckTool {
    fn name(&self) -> &str {
        "load_deck"
    }

    fn description(&self) -> &str {
        "Load a deck and return it with each card enriched from the card database (name, \
         HP, attacks, abilities, regulation mark, set). Pass the deck as `path` (TOML/JSON \
         file), inline `deck`, or pasted `decklist`. Use this at the start of a session."
    }

    fn input_schema(&self) -> Value {
        json!({ "type": "object", "properties": deck_input_schema_properties() })
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::READ_ONLY_LOCAL
    }

    async fn execute(&self, arguments: Value) -> Result<CallToolResult, ToolError> {
        let deck_file =
            deck_from_arguments(&arguments, &self.db).map_err(ToolError::InvalidArguments)?;

        let mut enriched_cards = Vec::new();
        for entry in &deck_file.cards {
            let card = match self.db.get_card_by_id(&entry.id) {
                Ok(card) => card,
                Err(e) => {
                    tracing::warn!(card_id = %entry.id, error = %e, "DB error during card lookup; card will be unenriched");
                    None
                }
            };
            enriched_cards.push(EnrichedDeckCard {
                id: entry.id.clone(),
                quantity: entry.quantity,
                card,
            });
        }

        let total: u32 = deck_file.cards.iter().map(|c| c.quantity).sum();
        let enriched = EnrichedDeck {
            name: deck_file.name,
            format: deck_file.format,
            regulation_marks: deck_file.regulation_marks,
            total_cards: total,
            cards: enriched_cards,
            meta: deck_file.meta,
        };

        let json_text = serde_json::to_string_pretty(&enriched)
            .map_err(|e| ToolError::ExecutionFailed(e.to_string()))?;

        Ok(CallToolResult {
            content: vec![Content::Text { text: json_text }],
            is_error: None,
        })
    }
}
