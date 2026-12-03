//! Read-only access to a `@johto-ai/tcg-data` SQLite snapshot (schema v1).
//!
//! The snapshot is built by pokemon-tcg-client (`packages/tools`, snapshot.ts):
//!
//! ```text
//! cards(id, set_id, normalized_name, supertype, types, subtypes, rarity,
//!       regulation_mark, number_key, release_date, search_text, data JSON)
//! sets(id, name, series, release_date, data JSON)
//! snapshot_metadata(key, value)   -- key 'identity' → {schemaVersion, source, counts, …}
//! ```
//!
//! Indexed columns are used for filtering; full card/set records are decoded from
//! the camelCase `data` JSON. This server no longer reads the legacy deckvault
//! `pokemon_cards` / `pokemon_card_sets` schema.

use crate::domains::card::*;
use crate::domains::error::DomainError;
use crate::domains::set::*;
use rusqlite::{params, Connection, OpenFlags};
use serde_json::Value;
use std::path::Path;
use std::sync::Mutex;

/// The tcg-data snapshot schema version this server understands.
pub const SUPPORTED_SCHEMA_VERSION: i64 = 1;

/// Identity of the opened snapshot, from `snapshot_metadata.identity`.
#[derive(Debug, Clone)]
pub struct SnapshotIdentity {
    pub schema_version: i64,
    pub data_version: String,
    pub source_repository: String,
    pub source_commit: String,
}

pub struct Database {
    conn: Mutex<Connection>,
    identity: SnapshotIdentity,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, DomainError> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let identity = read_identity(&conn)?;
        Ok(Self { conn: Mutex::new(conn), identity })
    }

    pub fn identity(&self) -> &SnapshotIdentity {
        &self.identity
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, DomainError> {
        self.conn.lock().map_err(|e| DomainError::Lock(e.to_string()))
    }

    pub fn get_card_by_id(&self, id: &str) -> Result<Option<PokemonCard>, DomainError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT data FROM cards WHERE id = ?1")?;
        let mut rows = stmt.query_map(params![id], |row| row.get::<_, String>(0))?;
        match rows.next() {
            Some(Ok(json)) => Ok(Some(card_from_json(&json)?)),
            Some(Err(e)) => Err(DomainError::Database(e)),
            None => Ok(None),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn search_cards_filtered(
        &self,
        name_query: Option<&str>,
        pokemon_type: Option<&str>,
        supertype: Option<&str>,
        rarity: Option<&str>,
        set_id: Option<&str>,
        hp_min: Option<i32>,
        hp_max: Option<i32>,
        limit: i64,
        standard_only: bool,
    ) -> Result<Vec<PokemonCard>, DomainError> {
        let conn = self.lock()?;

        let mut where_parts: Vec<&str> = Vec::new();
        let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

        if let Some(q) = name_query {
            // normalized_name is lower-cased and diacritic-free ("pokemon", "poke pad");
            // match it with a folded query, and fall back to the display name.
            where_parts.push("(normalized_name LIKE ? OR json_extract(data, '$.name') LIKE ?)");
            param_values.push(Box::new(format!("%{}%", fold_name(q))));
            param_values.push(Box::new(format!("%{q}%")));
        }
        if let Some(t) = pokemon_type {
            where_parts.push("types LIKE ?");
            param_values.push(Box::new(format!("%\"{t}\"%")));
        }
        if let Some(s) = supertype {
            where_parts.push("supertype = ?");
            param_values.push(Box::new(s.to_string()));
        }
        if let Some(r) = rarity {
            where_parts.push("rarity = ?");
            param_values.push(Box::new(r.to_string()));
        }
        if let Some(sid) = set_id {
            where_parts.push("set_id = ?");
            param_values.push(Box::new(sid.to_string()));
        }
        if let Some(min) = hp_min {
            where_parts.push("CAST(json_extract(data, '$.hp') AS INTEGER) >= ?");
            param_values.push(Box::new(min));
        }
        if let Some(max) = hp_max {
            where_parts.push("CAST(json_extract(data, '$.hp') AS INTEGER) <= ?");
            param_values.push(Box::new(max));
        }
        // Current Standard rotation. Basic Energy is always legal and carries no
        // regulation mark, but so does every card printed before marks existed —
        // identify Basic Energy by supertype/subtype instead of a blank mark.
        if standard_only {
            where_parts.push(
                "(regulation_mark IN ('H', 'I', 'J') \
                 OR (supertype = 'Energy' AND subtypes LIKE '%\"Basic\"%'))",
            );
        }

        let where_clause = if where_parts.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", where_parts.join(" AND "))
        };
        // Newest printings first, so a name search surfaces current reprints.
        let sql = format!(
            "SELECT data FROM cards {where_clause} ORDER BY release_date DESC, id LIMIT ?"
        );
        param_values.push(Box::new(limit));
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            param_values.iter().map(|p| p.as_ref()).collect();

        let mut stmt = conn.prepare(&sql)?;
        let rows: Vec<String> = stmt
            .query_map(param_refs.as_slice(), |row| row.get::<_, String>(0))?
            .filter_map(|r| r.ok())
            .collect();
        rows.iter().map(|j| card_from_json(j)).collect()
    }

    pub fn get_cards_in_set(&self, set_id: &str, limit: i64) -> Result<Vec<PokemonCard>, DomainError> {
        let conn = self.lock()?;
        let mut stmt =
            conn.prepare("SELECT data FROM cards WHERE set_id = ?1 ORDER BY number_key LIMIT ?2")?;
        let rows: Vec<String> = stmt
            .query_map(params![set_id, limit], |row| row.get::<_, String>(0))?
            .filter_map(|r| r.ok())
            .collect();
        rows.iter().map(|j| card_from_json(j)).collect()
    }

    pub fn list_sets(&self) -> Result<Vec<CardSet>, DomainError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT data FROM sets ORDER BY release_date DESC, id")?;
        let rows: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .filter_map(|r| r.ok())
            .collect();
        rows.iter().map(|j| set_from_json(j)).collect()
    }

    #[allow(dead_code)]
    pub fn get_set_by_id(&self, id: &str) -> Result<Option<CardSet>, DomainError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT data FROM sets WHERE id = ?1")?;
        let mut rows = stmt.query_map(params![id], |row| row.get::<_, String>(0))?;
        match rows.next() {
            Some(Ok(json)) => Ok(Some(set_from_json(&json)?)),
            Some(Err(e)) => Err(DomainError::Database(e)),
            None => Ok(None),
        }
    }

    pub fn card_count(&self) -> Result<i64, DomainError> {
        let conn = self.lock()?;
        Ok(conn.query_row("SELECT COUNT(*) FROM cards", [], |row| row.get(0))?)
    }

    pub fn set_count(&self) -> Result<i64, DomainError> {
        let conn = self.lock()?;
        Ok(conn.query_row("SELECT COUNT(*) FROM sets", [], |row| row.get(0))?)
    }

    /// Set IDs whose PTCGL code (`ptcgoCode`) matches, newest first. Several sets can
    /// share a code (e.g. "30C" = me55 + me55c), so callers disambiguate by card name.
    pub fn set_ids_for_code(&self, code: &str) -> Result<Vec<String>, DomainError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id FROM sets WHERE upper(json_extract(data, '$.ptcgoCode')) = upper(?1)
             ORDER BY release_date DESC, id",
        )?;
        let ids = stmt
            .query_map(params![code], |row| row.get::<_, String>(0))?
            .filter_map(Result::ok)
            .collect();
        Ok(ids)
    }

    /// Every printing whose deck-rules name equals `name`, newest first.
    pub fn printings_by_rules_name(&self, name: &str) -> Result<Vec<PokemonCard>, DomainError> {
        let conn = self.lock()?;
        let base = rules_name(name);
        let folded = fold_name(base);
        let mut stmt = conn.prepare(
            "SELECT data FROM cards WHERE normalized_name = ?1 OR normalized_name LIKE ?2
             ORDER BY release_date DESC, id",
        )?;
        let rows: Vec<String> = stmt
            .query_map(params![folded, format!("{folded} (%")], |row| row.get::<_, String>(0))?
            .filter_map(Result::ok)
            .collect();
        let mut cards = Vec::new();
        for json in rows {
            let card = card_from_json(&json)?;
            if fold_name(rules_name(&card.name)) == folded {
                cards.push(card);
            }
        }
        Ok(cards)
    }

    /// True when any printing with exactly this card name carries one of `marks`.
    /// Backs the same-name reprint rule: an older printing is legal when a
    /// current-mark reprint of the same name exists.
    pub fn has_printing_with_mark(&self, name: &str, marks: &[&str]) -> Result<bool, DomainError> {
        let conn = self.lock()?;
        // Compare by deck-rules name, so "Boss's Orders (Ghetsis)" and "Boss's Orders"
        // are one card. normalized_name narrows the scan (exact base name, or base
        // name plus a parenthetical); the rules-name comparison makes it exact.
        let base = rules_name(name);
        let folded = fold_name(base);
        let mut stmt = conn.prepare(
            "SELECT json_extract(data, '$.name'), regulation_mark FROM cards
             WHERE (normalized_name = ?1 OR normalized_name LIKE ?2)
               AND regulation_mark IS NOT NULL",
        )?;
        let found = stmt
            .query_map(params![folded, format!("{folded} (%")], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .filter_map(Result::ok)
            .any(|(printed, mark)| rules_name(&printed) == base && marks.contains(&mark.as_str()));
        Ok(found)
    }
}

/// Read and check `snapshot_metadata.identity`, so pointing the server at the
/// legacy deckvault DB (or any other file) fails fast with a clear message.
fn read_identity(conn: &Connection) -> Result<SnapshotIdentity, DomainError> {
    let raw: String = conn
        .query_row(
            "SELECT value FROM snapshot_metadata WHERE key = 'identity'",
            [],
            |row| row.get(0),
        )
        .map_err(|_| {
            DomainError::UnsupportedSnapshot(
                "no snapshot_metadata.identity row; this is not a @johto-ai/tcg-data snapshot \
                 (the legacy deckvault pokemon_cards database is no longer supported)"
                    .to_string(),
            )
        })?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| DomainError::ColumnParse {
        column: "snapshot_metadata.identity".to_string(),
        source: e,
    })?;
    let schema_version = v["schemaVersion"].as_i64().unwrap_or(-1);
    if schema_version != SUPPORTED_SCHEMA_VERSION {
        return Err(DomainError::UnsupportedSnapshot(format!(
            "tcg-data schemaVersion {schema_version}; this server supports {SUPPORTED_SCHEMA_VERSION}"
        )));
    }
    Ok(SnapshotIdentity {
        schema_version,
        data_version: str_or_empty(&v["dataVersion"]),
        source_repository: str_or_empty(&v["source"]["repository"]),
        source_commit: str_or_empty(&v["source"]["commit"]),
    })
}

/// The card's name for deck-construction rules: a trailing parenthetical is a
/// character/variant tag, not part of the name ("Boss's Orders (Ghetsis)" →
/// "Boss's Orders", "Professor's Research (Professor Turo)" → "Professor's Research").
pub fn rules_name(name: &str) -> &str {
    let trimmed = name.trim_end();
    if trimmed.ends_with(')') {
        if let Some(open) = trimmed.rfind(" (") {
            return trimmed[..open].trim_end();
        }
    }
    trimmed
}

/// Mirror of pokemon-tcg-client's `normalizeSearchText` for the common cases:
/// strip Latin diacritics, unify curly apostrophes, lower-case, collapse spaces.
pub fn fold_name(value: &str) -> String {
    let mapped: String = value
        .chars()
        .map(|c| match c {
            'é' | 'É' | 'è' | 'ê' | 'ë' => 'e',
            'á' | 'à' | 'â' | 'ä' | 'Á' => 'a',
            'í' | 'ï' | 'Í' => 'i',
            'ó' | 'ö' | 'ô' | 'Ó' => 'o',
            'ú' | 'ü' | 'Ú' => 'u',
            'ñ' => 'n',
            '’' | '‘' => '\'',
            other => other,
        })
        .collect::<String>()
        .to_lowercase();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn str_or_empty(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn opt_str(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

fn vec_of<T: serde::de::DeserializeOwned>(v: &Value) -> Vec<T> {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

/// tcg-data legalities are `{ format: { reportedStatus, status, source, … } }`.
/// Surface the upstream-reported status (e.g. "Legal"); note it is NOT
/// authoritative for Standard — regulation marks are.
fn legalities_from(v: &Value) -> Option<Legalities> {
    if !v.is_object() {
        return None;
    }
    let pick = |fmt: &str| opt_str(&v[fmt]["reportedStatus"]);
    Some(Legalities {
        unlimited: pick("unlimited"),
        expanded: pick("expanded"),
        standard: pick("standard"),
    })
}

fn card_from_json(json: &str) -> Result<PokemonCard, DomainError> {
    let v: Value = serde_json::from_str(json).map_err(|e| DomainError::ColumnParse {
        column: "cards.data".to_string(),
        source: e,
    })?;
    Ok(PokemonCard {
        id: str_or_empty(&v["id"]),
        name: str_or_empty(&v["name"]),
        supertype: str_or_empty(&v["supertype"]),
        subtypes: vec_of(&v["subtypes"]),
        hp: v["hp"].as_i64().map(|n| n as i32),
        types: vec_of(&v["types"]),
        evolves_from: opt_str(&v["evolvesFrom"]),
        evolves_to: vec_of(&v["evolvesTo"]),
        rules: vec_of(&v["rules"]),
        abilities: vec_of(&v["abilities"]),
        attacks: vec_of(&v["attacks"]),
        weaknesses: vec_of(&v["weaknesses"]),
        retreat_cost: vec_of(&v["retreatCost"]),
        converted_retreat_cost: v["convertedRetreatCost"].as_i64().map(|n| n as i32),
        set_id: str_or_empty(&v["setId"]),
        number: str_or_empty(&v["number"]),
        artist: opt_str(&v["artist"]),
        rarity: opt_str(&v["rarity"]),
        flavor_text: opt_str(&v["flavorText"]),
        national_pokedex_numbers: vec_of(&v["nationalPokedexNumbers"]),
        legalities: legalities_from(&v["legalities"]),
        images: serde_json::from_value(v["images"].clone()).ok(),
        tcgplayer_url: opt_str(&v["marketplace"]["tcgplayerUrl"]),
        cardmarket_url: opt_str(&v["marketplace"]["cardmarketUrl"]),
        regulation_mark: opt_str(&v["regulationMark"]),
    })
}

fn set_from_json(json: &str) -> Result<CardSet, DomainError> {
    let v: Value = serde_json::from_str(json).map_err(|e| DomainError::ColumnParse {
        column: "sets.data".to_string(),
        source: e,
    })?;
    Ok(CardSet {
        id: str_or_empty(&v["id"]),
        name: str_or_empty(&v["name"]),
        series: str_or_empty(&v["series"]),
        printed_total: v["printedTotal"].as_i64().map(|n| n as i32),
        total: v["cardCount"].as_i64().map(|n| n as i32),
        legalities: legalities_from(&v["legalities"]),
        ptcgo_code: opt_str(&v["ptcgoCode"]),
        release_date: opt_str(&v["releaseDate"]),
        updated_at: opt_str(&v["updatedAt"]),
        images: serde_json::from_value(v["images"].clone()).ok(),
    })
}

#[cfg(test)]
mod tests {
    use super::{fold_name, rules_name};

    #[test]
    fn rules_name_drops_character_parentheticals() {
        assert_eq!(rules_name("Boss's Orders (Ghetsis)"), "Boss's Orders");
        assert_eq!(rules_name("Professor's Research (Professor Turo)"), "Professor's Research");
        assert_eq!(rules_name("Mega Lopunny ex"), "Mega Lopunny ex");
    }

    #[test]
    fn fold_name_matches_tcg_data_normalized_names() {
        assert_eq!(fold_name("Poké Pad"), "poke pad");
        assert_eq!(fold_name("Lillie’s  Determination"), "lillie's determination");
        assert_eq!(fold_name("Mega Kangaskhan ex"), "mega kangaskhan ex");
    }
}
