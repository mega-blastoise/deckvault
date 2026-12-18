//! Card definitions as data (DESIGN.md §4.3). One TOML file per definition in
//! `cards/`, keyed by card name plus normalized text so reprints share one file.

use tcg_effects::CardDef;

include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// Test fixtures: trimmed tcg-data records and public decklists.
pub mod fixtures {
    pub const CARDS_JSON: &str = include_str!("../fixtures/cards.json");
    pub const DECKS: &[(&str, &str)] = &[
        (
            "dragapult-ex",
            include_str!("../fixtures/decks/dragapult-ex.txt"),
        ),
        (
            "alakazam-dudunsparce",
            include_str!("../fixtures/decks/alakazam-dudunsparce.txt"),
        ),
        (
            "festival-lead",
            include_str!("../fixtures/decks/festival-lead.txt"),
        ),
    ];
}

/// Every definition, parsed. Fails on the first file that doesn't parse.
pub fn definitions() -> Result<Vec<(String, CardDef)>, String> {
    FILES
        .iter()
        .map(|(file, src)| {
            tcg_effects::parse(src)
                .map(|d| (file.to_string(), d))
                .map_err(|e| format!("cards/{file}.toml: {e}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_definition_parses() {
        let defs = super::definitions().unwrap();
        assert!(!defs.is_empty());
        let mut keys: Vec<_> = defs
            .iter()
            .map(|(_, d)| (d.name.clone(), d.text.clone()))
            .collect();
        keys.sort();
        let n = keys.len();
        keys.dedup();
        assert_eq!(n, keys.len(), "two files define the same name and text");
    }
}
