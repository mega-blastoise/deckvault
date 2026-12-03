use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::domains::card::PokemonCard;
use crate::domains::db::{rules_name, Database};

/// Raw deck file as parsed from TOML or JSON — no card enrichment
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DeckFile {
    pub name: String,
    pub format: String,
    pub regulation_marks: Vec<String>,
    pub cards: Vec<DeckCardEntry>,
    pub meta: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DeckCardEntry {
    pub id: String,
    pub quantity: u32,
}

/// Inline deck passed as a tool argument; everything but `cards` is optional.
#[derive(Debug, Clone, Deserialize)]
struct InlineDeck {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    regulation_marks: Option<Vec<String>>,
    cards: Vec<DeckCardEntry>,
    #[serde(default)]
    meta: Option<std::collections::HashMap<String, String>>,
}

/// JSON Schema fragment shared by every deck tool: exactly one of `path`, `deck`
/// or `decklist` identifies the deck.
pub fn deck_input_schema_properties() -> serde_json::Value {
    serde_json::json!({
        "path": {
            "type": "string",
            "description": "Path to a deck TOML or JSON file on the server's machine"
        },
        "deck": {
            "type": "object",
            "description": "Inline deck: {name?, cards: [{id, quantity}]}. Card IDs are '<setId>-<number>' (e.g. 'me2-84'). Use this to test edits without writing a file.",
            "properties": {
                "name": { "type": "string" },
                "cards": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "quantity"],
                        "properties": { "id": { "type": "string" }, "quantity": { "type": "integer", "minimum": 1 } }
                    }
                }
            },
            "required": ["cards"]
        },
        "decklist": {
            "type": "string",
            "description": "Pasted Pokémon TCG Live export or RK9 list text; resolved as by import_decklist"
        }
    })
}

/// Resolve the deck named by a tool call's `path` / `deck` / `decklist` argument.
pub fn deck_from_arguments(arguments: &serde_json::Value, db: &Database) -> Result<DeckFile, String> {
    let given = ["path", "deck", "decklist"]
        .iter()
        .filter(|k| arguments.get(**k).is_some_and(|v| !v.is_null()))
        .count();
    if given != 1 {
        return Err("provide exactly one of: path, deck, decklist".to_string());
    }
    if let Some(path) = arguments.get("path").and_then(|v| v.as_str()) {
        return parse_deck_file(Path::new(path)).map_err(|e| format!("Failed to parse deck file: {e}"));
    }
    if let Some(deck) = arguments.get("deck") {
        let inline: InlineDeck =
            serde_json::from_value(deck.clone()).map_err(|e| format!("Invalid inline deck: {e}"))?;
        return Ok(DeckFile {
            name: inline.name.unwrap_or_else(|| "Inline deck".to_string()),
            format: inline.format.unwrap_or_else(|| "standard".to_string()),
            regulation_marks: inline
                .regulation_marks
                .unwrap_or_else(|| STANDARD_LEGAL_MARKS.iter().map(|s| s.to_string()).collect()),
            cards: inline.cards,
            meta: inline.meta,
        });
    }
    let text = arguments
        .get("decklist")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "decklist must be a string".to_string())?;
    let imported = crate::domains::decklist::import_decklist(db, text, None);
    if imported.unresolved_lines > 0 {
        let bad: Vec<String> = imported
            .lines
            .iter()
            .filter(|l| l.card_id.is_none())
            .map(|l| format!("line {}: {} ({})", l.line, l.raw.trim(), l.problem.clone().unwrap_or_default()))
            .collect();
        return Err(format!(
            "{} decklist line(s) could not be resolved; fix them or call import_decklist for details:\n{}",
            imported.unresolved_lines,
            bad.join("\n")
        ));
    }
    Ok(imported.deck)
}

/// Deck with full card data resolved from the database
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnrichedDeck {
    pub name: String,
    pub format: String,
    pub regulation_marks: Vec<String>,
    pub total_cards: u32,
    pub cards: Vec<EnrichedDeckCard>,
    pub meta: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnrichedDeckCard {
    pub quantity: u32,
    /// Full card data from SQLite; None if card ID not found in database
    pub card: Option<PokemonCard>,
    /// The original ID from the deck file (preserved even if lookup failed)
    pub id: String,
}

/// Result of format legality validation
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckValidationReport {
    pub valid: bool,
    pub violations: Vec<ValidationViolation>,
    pub total_cards: u32,
    pub unknown_card_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationViolation {
    pub rule: String,
    pub message: String,
    /// The card ID involved, if applicable
    pub card_id: Option<String>,
}

#[derive(Debug)]
pub enum ParseError {
    Io(std::io::Error),
    Toml(toml::de::Error),
    Json(serde_json::Error),
    UnsupportedExtension(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "IO error: {e}"),
            Self::Toml(e) => write!(f, "TOML parse error: {e}"),
            Self::Json(e) => write!(f, "JSON parse error: {e}"),
            Self::UnsupportedExtension(ext) => write!(f, "Unsupported file extension: {ext}"),
        }
    }
}

pub fn parse_deck_file(path: &Path) -> Result<DeckFile, ParseError> {
    let contents = std::fs::read_to_string(path).map_err(ParseError::Io)?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext {
        "toml" => toml::from_str(&contents).map_err(ParseError::Toml),
        "json" => serde_json::from_str(&contents).map_err(ParseError::Json),
        other => Err(ParseError::UnsupportedExtension(other.to_string())),
    }
}

/// Legal regulation marks for current Standard format (HIJ rotation)
const STANDARD_LEGAL_MARKS: &[&str] = &["H", "I", "J"];

pub fn validate_deck(deck: &DeckFile, db: &Database) -> DeckValidationReport {
    let mut violations = Vec::new();
    let mut unknown_ids = Vec::new();

    // R1: total count
    let total: u32 = deck.cards.iter().map(|c| c.quantity).sum();
    if total != 60 {
        violations.push(ValidationViolation {
            rule: "R1".to_string(),
            message: format!("Deck contains {total} cards; exactly 60 required"),
            card_id: None,
        });
    }

    // R2: duplicate IDs
    let mut seen = std::collections::HashSet::new();
    for entry in &deck.cards {
        if !seen.insert(&entry.id) {
            violations.push(ValidationViolation {
                rule: "R2".to_string(),
                message: format!("Duplicate card ID: {}", entry.id),
                card_id: Some(entry.id.clone()),
            });
        }
    }

    // R3: quantity bounds
    for entry in &deck.cards {
        if entry.quantity == 0 || entry.quantity > 60 {
            violations.push(ValidationViolation {
                rule: "R3".to_string(),
                message: format!(
                    "Card {} has invalid quantity {}",
                    entry.id, entry.quantity
                ),
                card_id: Some(entry.id.clone()),
            });
        }
    }

    // R5: format string
    if deck.format != "standard" {
        violations.push(ValidationViolation {
            rule: "R5".to_string(),
            message: format!(
                "Unknown format \"{}\"; only \"standard\" is supported",
                deck.format
            ),
            card_id: None,
        });
    }

    // R6: regulation marks declared
    if deck.regulation_marks.is_empty() {
        violations.push(ValidationViolation {
            rule: "R6".to_string(),
            message: "regulation_marks must not be empty".to_string(),
            card_id: None,
        });
    }

    // Enrich cards from DB for R4, R7–R9 and legality checks.
    // R4 counts copies by card NAME across printings (official rule), so it is
    // evaluated after the loop from this map.
    let mut copies_by_name: std::collections::BTreeMap<String, (u32, Vec<String>)> =
        std::collections::BTreeMap::new();
    let mut ace_spec_total: u32 = 0;
    let mut radiant_total: u32 = 0;
    let mut basic_pokemon_total: u32 = 0;

    for entry in &deck.cards {
        match db.get_card_by_id(&entry.id) {
            Ok(Some(card)) => {
                let is_basic_energy = card.supertype == "Energy"
                    && card.subtypes.iter().any(|s| s == "Basic");
                let has_subtype = |s: &str| card.subtypes.iter().any(|x| x.eq_ignore_ascii_case(s));

                if !is_basic_energy {
                    let slot = copies_by_name.entry(rules_name(&card.name).to_string()).or_default();
                    slot.0 += entry.quantity;
                    slot.1.push(entry.id.clone());
                }
                if has_subtype("ACE SPEC") {
                    ace_spec_total += entry.quantity;
                }
                if has_subtype("Radiant") {
                    radiant_total += entry.quantity;
                }
                if card.supertype == "Pokémon" && has_subtype("Basic") {
                    basic_pokemon_total += entry.quantity;
                }

                // Legality: regulation mark. Basic Energy is legal in every
                // format regardless of mark. Everything else must carry a
                // current mark — a blank one means the card predates marks
                // entirely (pre Sword & Shield) and so rotated out long ago —
                // unless a same-name reprint with a current mark exists.
                if !is_basic_energy {
                    let mark = card.regulation_mark.as_deref().unwrap_or("");
                    let reprinted = !STANDARD_LEGAL_MARKS.contains(&mark)
                        && db
                            .has_printing_with_mark(&card.name, STANDARD_LEGAL_MARKS)
                            .unwrap_or(false);
                    if !STANDARD_LEGAL_MARKS.contains(&mark) && !reprinted {
                        violations.push(ValidationViolation {
                            rule: "LEGALITY".to_string(),
                            message: if mark.is_empty() {
                                format!(
                                    "\"{}\" ({}) has no regulation mark; not legal in current Standard (H/I/J)",
                                    card.name, entry.id
                                )
                            } else {
                                format!(
                                    "\"{}\" ({}) has regulation mark {}; not legal in current Standard (H/I/J)",
                                    card.name, entry.id, mark
                                )
                            },
                            card_id: Some(entry.id.clone()),
                        });
                    }
                }
            }
            Ok(None) => {
                unknown_ids.push(entry.id.clone());
            }
            Err(e) => {
                tracing::warn!(card_id = %entry.id, error = %e, "DB error during card lookup; treating as unknown");
                unknown_ids.push(entry.id.clone());
            }
        }
    }

    // R4: four-copy limit by card name (Basic Energy exempt)
    for (name, (count, ids)) in &copies_by_name {
        if *count > 4 {
            violations.push(ValidationViolation {
                rule: "R4".to_string(),
                message: format!(
                    "\"{name}\" appears {count} times across {}; max 4 copies per name for non-Basic Energy",
                    ids.join(", ")
                ),
                card_id: ids.first().cloned(),
            });
        }
    }

    // R7: at least one Basic Pokémon
    if basic_pokemon_total == 0 && !deck.cards.is_empty() {
        violations.push(ValidationViolation {
            rule: "R7".to_string(),
            message: "Deck contains no Basic Pokémon; at least 1 is required".to_string(),
            card_id: None,
        });
    }

    // R8: at most one ACE SPEC card in total
    if ace_spec_total > 1 {
        violations.push(ValidationViolation {
            rule: "R8".to_string(),
            message: format!("Deck contains {ace_spec_total} ACE SPEC cards; at most 1 allowed"),
            card_id: None,
        });
    }

    // R9: at most one Radiant Pokémon in total
    if radiant_total > 1 {
        violations.push(ValidationViolation {
            rule: "R9".to_string(),
            message: format!("Deck contains {radiant_total} Radiant Pokémon; at most 1 allowed"),
            card_id: None,
        });
    }

    DeckValidationReport {
        valid: violations.is_empty() && unknown_ids.is_empty(),
        violations,
        total_cards: total,
        unknown_card_ids: unknown_ids,
    }
}
