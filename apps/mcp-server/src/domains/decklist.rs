//! Parse pasted decklists (Pokémon TCG Live exports and RK9 tournament lists) and
//! resolve every line to a card ID in the tcg-data snapshot.
//!
//! Contract: no line is silently dropped. Every non-blank line is either a known
//! header, or it becomes an [`ImportedLine`] — resolved, or carrying a `problem`.
//!
//! Supported line shapes:
//! - PTCGL:        `3 Buneary PFL 83`, `1 Mew ex 30C 66`, `4 Team Rocket's Mewtwo ex PR-SV 205`
//! - RK9 Pokémon:  `1 Munkidori TWM-95 : H`
//! - Name only:    `4 Ultra Ball`, `1 Hero's Cape - ACESPEC`, `4 Psychic Energy - Basic`
//! - Headers:      `Pokémon: 13`, `Trainer (34)`, `Total Cards: 60`, …

use serde::Serialize;

use crate::domains::card::PokemonCard;
use crate::domains::db::{fold_name, rules_name, Database};
use crate::domains::deck::{DeckCardEntry, DeckFile};

const STANDARD_MARKS: &[&str] = &["H", "I", "J"];

/// PTCGL / community promo codes that differ from tcg-data's `ptcgoCode`.
const SET_CODE_ALIASES: &[(&str, &str)] = &[
    ("SVP", "PR-SV"),
    ("SWSHP", "PR-SW"),
    ("SMP", "PR-SM"),
    ("XYP", "PR-XY"),
    ("BWP", "PR-BLW"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedLine {
    pub line: usize,
    pub raw: String,
    pub quantity: u32,
    pub name: String,
    pub set_code: Option<String>,
    pub number: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LineParse {
    Blank,
    Header,
    Card(ParsedLine),
    Unparsed { line: usize, raw: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedLine {
    pub line: usize,
    pub raw: String,
    pub quantity: u32,
    pub name: String,
    pub set_code: Option<String>,
    pub number: Option<String>,
    pub card_id: Option<String>,
    pub resolved_name: Option<String>,
    pub regulation_mark: Option<String>,
    /// "exact" (set code + number), "by_name" (newest Standard-legal printing), or "unresolved".
    pub resolution: &'static str,
    pub problem: Option<String>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub lines: Vec<ImportedLine>,
    pub unresolved_lines: usize,
    pub total_cards: u32,
    pub deck: DeckFile,
}

pub fn parse_line(line_no: usize, raw: &str) -> LineParse {
    let text = raw.trim();
    // Blank, or layout debris with no letters/digits (RK9 PDF text has "|  |" rows).
    if !text.chars().any(char::is_alphanumeric) {
        return LineParse::Blank;
    }
    if is_header(text) {
        return LineParse::Header;
    }
    let (qty_token, rest) = match text.split_once(char::is_whitespace) {
        Some(parts) => parts,
        None => return LineParse::Unparsed { line: line_no, raw: raw.to_string() },
    };
    let quantity = match qty_token.trim_end_matches(['x', 'X']).parse::<u32>() {
        Ok(q) if q > 0 => q,
        _ => return LineParse::Unparsed { line: line_no, raw: raw.to_string() },
    };

    let mut body = rest.trim().to_string();
    // RK9: trailing " : H" regulation-mark annotation.
    if let Some((left, mark)) = body.rsplit_once(" : ") {
        if mark.trim().len() == 1 && mark.trim().chars().all(|c| c.is_ascii_uppercase()) {
            body = left.trim().to_string();
        }
    }
    // RK9 name-only suffixes.
    for suffix in [" - ACESPEC", " - ACE SPEC", " - Basic", " - Special"] {
        if let Some(stripped) = body.strip_suffix(suffix) {
            body = stripped.trim().to_string();
        }
    }

    let tokens: Vec<&str> = body.split_whitespace().collect();
    let card = |name: String, set_code: Option<String>, number: Option<String>| {
        LineParse::Card(ParsedLine {
            line: line_no,
            raw: raw.to_string(),
            quantity,
            name: list_card_name(&name),
            set_code,
            number,
        })
    };

    // PTCGL: "<name…> <CODE> <NUMBER>"
    if tokens.len() >= 3 {
        let (code, number) = (tokens[tokens.len() - 2], tokens[tokens.len() - 1]);
        if is_set_code(code) && is_card_number(number) {
            let name = tokens[..tokens.len() - 2].join(" ");
            return card(name, Some(code.to_string()), Some(number.to_string()));
        }
    }
    // RK9 Pokémon: "<name…> <CODE>-<NUMBER>"
    if tokens.len() >= 2 {
        let last = tokens[tokens.len() - 1];
        if let Some((code, number)) = last.rsplit_once('-') {
            if is_set_code(code) && is_card_number(number) {
                let name = tokens[..tokens.len() - 1].join(" ");
                return card(name, Some(code.to_string()), Some(number.to_string()));
            }
        }
    }
    if tokens.is_empty() {
        return LineParse::Unparsed { line: line_no, raw: raw.to_string() };
    }
    card(tokens.join(" "), None, None)
}

fn is_header(text: &str) -> bool {
    let lower = text.to_lowercase();
    let starts = ["pokémon", "pokemon", "trainer", "energy", "total cards"];
    starts.iter().any(|s| {
        lower.strip_prefix(s).is_some_and(|rest| {
            let rest = rest.trim();
            rest.is_empty()
                || rest.starts_with(':')
                || (rest.starts_with('(') && rest.ends_with(')'))
                || rest.starts_with("s:") // "Trainers: 30"
                || rest.starts_with("s (")
        })
    })
}

/// "PFL", "30C", "PR-SV", "SVE", "SVP" — 2–6 chars, upper-case letters/digits/hyphen,
/// at least one letter.
fn is_set_code(token: &str) -> bool {
    (2..=6).contains(&token.len())
        && token.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
        && token.chars().any(|c| c.is_ascii_uppercase())
        && !token.starts_with('-')
        && !token.ends_with('-')
}

/// "83", "066", "TG12", "GG05", "SV107", "185a" — optional letter prefix, digits,
/// optional single lower-case letter suffix.
fn is_card_number(token: &str) -> bool {
    let rest = token.trim_start_matches(|c: char| c.is_ascii_uppercase());
    let digits = rest.trim_end_matches(|c: char| c.is_ascii_lowercase());
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && token.len() - digits.len() <= 3
        && rest.len() - digits.len() <= 1
}

/// PTCGL energy symbols, e.g. "Basic {R} Energy" → "Basic Fire Energy".
const ENERGY_SYMBOLS: &[(&str, &str)] = &[
    ("{R}", "Fire"),
    ("{W}", "Water"),
    ("{G}", "Grass"),
    ("{L}", "Lightning"),
    ("{P}", "Psychic"),
    ("{F}", "Fighting"),
    ("{D}", "Darkness"),
    ("{M}", "Metal"),
    ("{Y}", "Fairy"),
    ("{C}", "Colorless"),
];

/// The list's card name with PTCGL energy symbols spelled out.
pub fn list_card_name(name: &str) -> String {
    let mut out = name.to_string();
    for (symbol, word) in ENERGY_SYMBOLS {
        out = out.replace(symbol, word);
    }
    out
}

fn is_basic_energy_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(" energy")
        && ENERGY_SYMBOLS.iter().any(|(_, word)| lower.contains(&word.to_lowercase()))
        && (lower.starts_with("basic ") || lower.split_whitespace().count() == 2)
}

fn canonical_code(code: &str) -> String {
    let upper = code.to_ascii_uppercase();
    SET_CODE_ALIASES
        .iter()
        .find(|(alias, _)| *alias == upper)
        .map(|(_, canonical)| canonical.to_string())
        .unwrap_or(upper)
}

fn names_match(list_name: &str, card_name: &str) -> bool {
    let a = fold_name(rules_name(list_name));
    let b = fold_name(rules_name(card_name));
    a == b || format!("basic {a}") == b
}

fn is_standard(card: &PokemonCard) -> bool {
    let basic_energy = card.supertype == "Energy" && card.subtypes.iter().any(|s| s == "Basic");
    basic_energy
        || card.regulation_mark.as_deref().is_some_and(|m| STANDARD_MARKS.contains(&m))
}

/// Exact printing from set code + number; several sets may share a code, so the
/// card name decides. Falls back to the only candidate when names differ (warned).
fn resolve_exact(db: &Database, p: &ParsedLine) -> Option<(PokemonCard, Option<String>)> {
    let (code, number) = (p.set_code.as_ref()?, p.number.as_ref()?);
    let set_ids = db.set_ids_for_code(&canonical_code(code)).ok()?;
    let trimmed = number.trim_start_matches('0');
    let numbers: Vec<&str> = if trimmed.is_empty() || trimmed == number {
        vec![number.as_str()]
    } else {
        vec![number.as_str(), trimmed]
    };
    let mut candidates = Vec::new();
    for sid in &set_ids {
        for n in &numbers {
            if let Ok(Some(card)) = db.get_card_by_id(&format!("{sid}-{n}")) {
                candidates.push(card);
            }
        }
    }
    if let Some(hit) = candidates.iter().find(|c| names_match(&p.name, &c.name)) {
        return Some((hit.clone(), None));
    }
    match candidates.as_slice() {
        [only] => Some((
            only.clone(),
            Some(format!("name differs: list \"{}\" vs card \"{}\"", p.name, only.name)),
        )),
        _ => None,
    }
}

/// Newest Standard-legal printing with this deck-rules name ("Psychic Energy" also
/// matches "Basic Psychic Energy").
fn resolve_by_name(db: &Database, name: &str) -> Option<PokemonCard> {
    let mut printings = db.printings_by_rules_name(name).ok().unwrap_or_default();
    if printings.is_empty() && name.to_lowercase().ends_with(" energy") {
        printings = db.printings_by_rules_name(&format!("Basic {name}")).ok().unwrap_or_default();
    }
    printings.iter().find(|c| is_standard(c)).cloned().or_else(|| printings.first().cloned())
}

pub fn import_decklist(db: &Database, text: &str, deck_name: Option<&str>) -> ImportResult {
    let mut lines = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        match parse_line(i + 1, raw) {
            LineParse::Blank | LineParse::Header => {}
            LineParse::Unparsed { line, raw } => lines.push(ImportedLine {
                line,
                raw: raw.clone(),
                quantity: 0,
                name: raw.trim().to_string(),
                set_code: None,
                number: None,
                card_id: None,
                resolved_name: None,
                regulation_mark: None,
                resolution: "unresolved",
                problem: Some("could not parse line (expected \"<qty> <name> [<SET> <number>]\")".to_string()),
                warning: None,
            }),
            LineParse::Card(p) => {
                let (card, resolution, mut warning) = match resolve_exact(db, &p) {
                    Some((card, warn)) => (Some(card), "exact", warn),
                    None => match resolve_by_name(db, &p.name) {
                        Some(card) => {
                            // Basic Energy printings are interchangeable, and lists cite
                            // energy sets (e.g. MEE) that card data may not carry; no warning.
                            let warn = p.set_code.as_ref().filter(|_| !is_basic_energy_name(&p.name)).map(|code| {
                                format!(
                                    "{code} {} not found; used newest printing by name",
                                    p.number.clone().unwrap_or_default()
                                )
                            });
                            (Some(card), "by_name", warn)
                        }
                        None => (None, "unresolved", None),
                    },
                };
                let problem = match &card {
                    None => Some(format!("no card named \"{}\" in the snapshot", p.name)),
                    Some(c) if !is_standard(c)
                        && !db.has_printing_with_mark(&c.name, STANDARD_MARKS).unwrap_or(false) =>
                    {
                        Some(format!("\"{}\" has no Standard-legal (H/I/J) printing", c.name))
                    }
                    _ => None,
                };
                if let (Some(c), None) = (&card, &problem) {
                    if !is_standard(c) && warning.is_none() {
                        warning = Some(format!(
                            "printing is mark {} but legal via a same-name H/I/J reprint",
                            c.regulation_mark.as_deref().unwrap_or("-")
                        ));
                    }
                }
                lines.push(ImportedLine {
                    line: p.line,
                    raw: p.raw.clone(),
                    quantity: p.quantity,
                    name: p.name.clone(),
                    set_code: p.set_code.clone(),
                    number: p.number.clone(),
                    card_id: card.as_ref().map(|c| c.id.clone()),
                    resolved_name: card.as_ref().map(|c| c.name.clone()),
                    regulation_mark: card.as_ref().and_then(|c| c.regulation_mark.clone()),
                    resolution,
                    problem,
                    warning,
                });
            }
        }
    }

    // Merge duplicate printings (e.g. "1 Energy Switch" + "2 Energy Switch").
    let mut cards: Vec<DeckCardEntry> = Vec::new();
    for l in &lines {
        if let Some(id) = &l.card_id {
            match cards.iter_mut().find(|c| &c.id == id) {
                Some(entry) => entry.quantity += l.quantity,
                None => cards.push(DeckCardEntry { id: id.clone(), quantity: l.quantity }),
            }
        }
    }
    let total_cards = lines.iter().map(|l| l.quantity).sum();
    let unresolved_lines = lines.iter().filter(|l| l.card_id.is_none()).count();
    ImportResult {
        unresolved_lines,
        total_cards,
        deck: DeckFile {
            name: deck_name.unwrap_or("Imported deck").to_string(),
            format: "standard".to_string(),
            regulation_marks: STANDARD_MARKS.iter().map(|s| s.to_string()).collect(),
            cards,
            meta: None,
        },
        lines,
    }
}

/// Render a deck as johto TOML (the CLI's deck file format).
pub fn deck_to_toml(deck: &DeckFile, db: &Database) -> String {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut out = format!(
        "name = \"{}\"\nformat = \"{}\"\nregulation_marks = [{}]\n",
        esc(&deck.name),
        esc(&deck.format),
        deck.regulation_marks.iter().map(|m| format!("\"{}\"", esc(m))).collect::<Vec<_>>().join(", ")
    );
    for entry in &deck.cards {
        let label = db
            .get_card_by_id(&entry.id)
            .ok()
            .flatten()
            .map(|c| format!("  # {} [{}]", c.name, c.regulation_mark.as_deref().unwrap_or("-")))
            .unwrap_or_default();
        out.push_str(&format!(
            "\n[[cards]]\nid = \"{}\"{label}\nquantity = {}\n",
            esc(&entry.id),
            entry.quantity
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(raw: &str) -> ParsedLine {
        match parse_line(1, raw) {
            LineParse::Card(p) => p,
            other => panic!("expected card for {raw:?}, got {other:?}"),
        }
    }

    #[test]
    fn parses_ptcgl_lines_including_digit_leading_codes() {
        let p = card("1 Mew ex 30C 66");
        assert_eq!((p.quantity, p.name.as_str()), (1, "Mew ex"));
        assert_eq!((p.set_code.as_deref(), p.number.as_deref()), (Some("30C"), Some("66")));
        let p = card("4 Team Rocket's Mewtwo ex PR-SV 205");
        assert_eq!(p.set_code.as_deref(), Some("PR-SV"));
        let p = card("2 Pokégear 3.0 BLK 84");
        assert_eq!(p.name, "Pokégear 3.0");
        let p = card("1 Lillie's Clefairy ex ASC 280");
        assert_eq!((p.name.as_str(), p.number.as_deref()), ("Lillie's Clefairy ex", Some("280")));
    }

    // Ported from the retired deck-cli TypeScript parser tests.
    const PTCGL_SAMPLE: &str = "Pokémon: 3\n1 Budew ASC 16\n4 Ethan's Cyndaquil DRI 32\n2 Dudunsparce TEF 129\n\n\
        Trainer: 2\n2 Boss's Orders PAL 172\n3 Poké Pad POR 81\n\nEnergy: 1\n6 Basic {R} Energy MEE 2\n\nTotal Cards: 60";

    #[test]
    fn ptcgl_sample_skips_headers_and_keeps_every_card_line() {
        let cards: Vec<ParsedLine> = PTCGL_SAMPLE
            .lines()
            .enumerate()
            .filter_map(|(i, l)| match parse_line(i + 1, l) {
                LineParse::Card(p) => Some(p),
                LineParse::Unparsed { raw, .. } => panic!("unparsed: {raw}"),
                _ => None,
            })
            .collect();
        assert_eq!(cards.len(), 6);
        assert_eq!((cards[0].quantity, cards[0].name.as_str()), (1, "Budew"));
        assert_eq!((cards[1].name.as_str(), cards[1].set_code.as_deref()), ("Ethan's Cyndaquil", Some("DRI")));
        assert_eq!(cards.iter().map(|c| c.quantity).sum::<u32>(), 18);
        assert!(!cards.iter().any(|c| c.name == "Pokémon" || c.name == "Total Cards"));
        assert_eq!(cards[5].name, "Basic Fire Energy", "PTCGL {{R}} symbol spelled out");
    }

    #[test]
    fn names_with_digits_and_punctuation() {
        assert_eq!(card("3 Team Rocket's Petrel DRI 176").name, "Team Rocket's Petrel");
        assert_eq!(card("2 Mega Sharpedo ex MEG 40").name, "Mega Sharpedo ex");
    }

    #[test]
    fn parses_rk9_and_name_only_lines() {
        let p = card("1 Munkidori TWM-95 : H");
        assert_eq!((p.name.as_str(), p.set_code.as_deref(), p.number.as_deref()), ("Munkidori", Some("TWM"), Some("95")));
        let p = card("1 Hero's Cape - ACESPEC");
        assert_eq!((p.name.as_str(), p.set_code.as_ref()), ("Hero's Cape", None));
        let p = card("4 Psychic Energy - Basic");
        assert_eq!(p.name, "Psychic Energy");
        let p = card("4 Ultra Ball");
        assert_eq!((p.name.as_str(), p.set_code.as_ref()), ("Ultra Ball", None));
    }

    #[test]
    fn recognises_headers_and_reports_garbage() {
        for h in ["Pokémon: 13", "Trainer: 13", "Energy: 3", "Total Cards: 60", "Pokemon (16)", "Trainer (34)"] {
            assert_eq!(parse_line(1, h), LineParse::Header, "{h}");
        }
        assert_eq!(parse_line(3, "          |  | "), LineParse::Blank);
        assert!(matches!(parse_line(4, "Mew ex 30C 66"), LineParse::Unparsed { line: 4, .. }));
        assert!(matches!(parse_line(5, "Deck notes go here"), LineParse::Unparsed { .. }));
    }
}
