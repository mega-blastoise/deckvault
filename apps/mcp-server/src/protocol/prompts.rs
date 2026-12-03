//! MCP prompts. The deck-coach rules are the single source of truth for both the
//! johto CLI (which fetches them via `prompts/get` to build its system prompt) and
//! any MCP harness (Claude Code, KiroCrew) that drives deck chats directly.

use serde_json::{json, Value};

pub const DECK_COACH_NAME: &str = "deck_coach";

/// Competitive Standard coaching rules, compiled into the binary.
pub const DECK_COACH_RULES: &str = include_str!("../../prompts/deck-coach.md");

pub fn list() -> Value {
    json!({
        "prompts": [{
            "name": DECK_COACH_NAME,
            "description": "Competitive Pokémon TCG Standard deck coach: current rotation (H/I/J), \
                            deck-construction rules, rotated cards to avoid, prize-trade math and \
                            how to use this server's tools. Optionally seeds the chat with a pasted decklist.",
            "arguments": [{
                "name": "decklist",
                "description": "Optional pasted Pokémon TCG Live / RK9 list to start the session with",
                "required": false
            }]
        }]
    })
}

/// `prompts/get` result, or `None` for an unknown prompt name.
pub fn get(name: &str, arguments: Option<&Value>) -> Option<Value> {
    if name != DECK_COACH_NAME {
        return None;
    }
    let mut text = DECK_COACH_RULES.to_string();
    if let Some(list) = arguments
        .and_then(|a| a.get("decklist"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        text.push_str(
            "\n## Session deck\n\nThe user pasted this decklist. Call import_decklist with it first, \
             report any unresolved lines and validation problems, then coach.\n\n```\n",
        );
        text.push_str(list.trim());
        text.push_str("\n```\n");
    }
    Some(json!({
        "description": "Competitive Pokémon TCG Standard deck coach",
        "messages": [{ "role": "user", "content": { "type": "text", "text": text } }]
    }))
}
