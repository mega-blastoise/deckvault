use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::domains::db::Database;
use crate::domains::deck::{deck_from_arguments, deck_input_schema_properties, validate_deck};
use crate::protocol::mcp::{CallToolResult, Content};
use crate::registry::tool::{Tool, ToolAnnotations, ToolError};

pub struct ValidateDeckTool {
    db: Arc<Database>,
}

impl ValidateDeckTool {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }
}

#[async_trait]
impl Tool for ValidateDeckTool {
    fn name(&self) -> &str {
        "validate_deck"
    }

    fn description(&self) -> &str {
        "Validate a deck for current Standard (regulation marks H/I/J). Checks: exactly 60 \
         cards; max 4 copies per card name across printings (Basic Energy exempt); at least \
         1 Basic Pokémon; at most 1 ACE SPEC; at most 1 Radiant; every card legal by its \
         regulation mark or a same-name H/I/J reprint. Pass the deck as `path`, inline \
         `deck`, or pasted `decklist`. Returns a structured violation report."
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
        let report = validate_deck(&deck_file, &self.db);
        let json_text = serde_json::to_string_pretty(&report)
            .map_err(|e| ToolError::ExecutionFailed(e.to_string()))?;

        Ok(CallToolResult {
            content: vec![Content::Text { text: json_text }],
            is_error: Some(false),
        })
    }
}
