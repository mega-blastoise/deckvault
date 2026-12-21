//! Card facts from tcg-data, matched to effect definitions.
//!
//! tcg-data is the only source of printed facts (DESIGN.md §3.2). A printing
//! is matched to a definition when its name and normalized effect text
//! (`effect_text`) both equal the definition's, so reprints share one
//! definition and a reprint with changed text is never silently covered.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;
use tcg_effects::{
    CardDef, EnergyType, Filter, Needs, Stage, Status, Supertype, TrainerKind, Trigger,
};

/// A tcg-data card record (`cards.data`), the fields the engine reads.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardData {
    pub id: String,
    pub name: String,
    pub supertype: String,
    #[serde(default)]
    pub subtypes: Option<Vec<String>>,
    #[serde(default)]
    pub hp: Option<u16>,
    #[serde(default)]
    pub types: Option<Vec<String>>,
    #[serde(default)]
    pub evolves_from: Option<String>,
    #[serde(default)]
    pub converted_retreat_cost: Option<u8>,
    #[serde(default)]
    pub abilities: Option<Vec<AbilityData>>,
    #[serde(default)]
    pub attacks: Option<Vec<AttackData>>,
    #[serde(default)]
    pub rules: Option<Vec<String>>,
    #[serde(default)]
    pub weaknesses: Option<Vec<TypeValue>>,
    #[serde(default)]
    pub resistances: Option<Vec<TypeValue>>,
}

/// A Weakness or Resistance entry: a type and a value such as "×2" or "-30".
#[derive(Debug, Clone, Deserialize)]
pub struct TypeValue {
    #[serde(rename = "type")]
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AbilityData {
    pub name: String,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttackData {
    pub name: String,
    #[serde(default)]
    pub cost: Option<Vec<String>>,
    #[serde(default)]
    pub damage: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pokemon { stage: Stage },
    Trainer(TrainerKind),
    Energy { basic: bool },
}

#[derive(Debug, Clone)]
pub struct AttackInfo {
    pub name: String,
    pub cost: Vec<EnergyType>,
    pub base: u16,
}

/// How far a card is implemented (DESIGN.md §4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    /// Nothing to implement: Basic Energy, or a Pokémon with no Ability and
    /// no attack text.
    Vanilla,
    Implemented,
    Provisional,
    /// A definition with `todo` steps: some text is not implemented.
    Partial,
    /// Has text no definition covers.
    Missing,
}

#[derive(Debug, Clone)]
pub struct CardInfo {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub hp: u16,
    pub ptype: Option<EnergyType>,
    pub evolves_from: Option<String>,
    pub retreat: u8,
    pub rule_box: bool,
    pub ex: bool,
    /// Mega Evolution Pokémon.
    pub mega: bool,
    /// Tera Pokémon: no attack damage while on the Bench.
    pub tera: bool,
    /// Future Pokémon (Iron Thorns ex): unaffected by Initialization.
    pub future: bool,
    pub ace_spec: bool,
    /// Prize cards the opponent takes when this Pokémon is Knocked Out.
    pub prize_value: u8,
    /// Weakness (×2) to this type.
    pub weakness: Option<EnergyType>,
    /// Resistance: damage from this type is reduced by the amount.
    pub resistance: Option<(EnergyType, u16)>,
    /// Basic Energy type.
    pub energy_type: Option<EnergyType>,
    pub attacks: Vec<AttackInfo>,
    pub abilities: Vec<String>,
    pub text: String,
    pub def: Option<Arc<CardDef>>,
    pub coverage: Coverage,
    /// Has unimplemented text that only acts on an opponent. Complete for
    /// goldfish games; must be implemented before two-player games (Phase 2).
    pub opponent_pending: bool,
}

impl CardInfo {
    pub fn basic_energy(&self) -> bool {
        matches!(self.kind, Kind::Energy { basic: true })
    }

    pub fn is_basic_pokemon(&self) -> bool {
        matches!(
            self.kind,
            Kind::Pokemon {
                stage: Stage::Basic
            }
        )
    }
    pub fn is_pokemon(&self) -> bool {
        matches!(self.kind, Kind::Pokemon { .. })
    }
    pub fn stage(&self) -> Option<Stage> {
        match self.kind {
            Kind::Pokemon { stage } => Some(stage),
            _ => None,
        }
    }
}

/// Index of a card in the catalog.
pub type CardIdx = u16;

#[derive(Debug, Default)]
pub struct Catalog {
    pub cards: Vec<CardInfo>,
    by_id: HashMap<String, CardIdx>,
    /// Pokémon name → the name it evolves from, across every loaded record
    /// (Rare Candy needs the Stage 1 even when the deck doesn't play it).
    pub evolves_from: HashMap<String, String>,
}

pub const REMINDERS: &[&str] = &[
    "You may play only 1 Supporter card during your turn",
    "You may play any number of Item cards during your turn",
    "You may play only 1 Stadium card during your turn",
    "You may attach any number of Pokémon Tools to your Pokémon during your turn",
    "Attach a Pokémon Tool to 1 of your Pokémon that doesn't already have a Pokémon Tool attached",
    "ACE SPEC:",
    "You can't have more than 1 ACE SPEC card in your deck",
];

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text a definition must match: Abilities and attacks for Pokémon, rules
/// text without reminder lines for Trainers and Energy. Whitespace is
/// collapsed because it varies between printings in tcg-data.
pub fn effect_text(c: &CardData) -> String {
    let mut lines = Vec::new();
    for a in c.abilities.iter().flatten() {
        lines.push(squash(&format!(
            "Ability {}: {}",
            a.name,
            a.text.as_deref().unwrap_or("")
        )));
    }
    for a in c.attacks.iter().flatten() {
        let cost = a.cost.as_deref().unwrap_or(&[]).join(",");
        lines.push(squash(&format!(
            "Attack {} [{}] {}: {}",
            a.name,
            cost,
            a.damage.as_deref().unwrap_or(""),
            a.text.as_deref().unwrap_or("")
        )));
    }
    if c.supertype != "Pokémon" {
        for r in c.rules.iter().flatten() {
            let r = squash(r);
            if !REMINDERS.iter().any(|p| r.starts_with(p)) {
                lines.push(r);
            }
        }
    }
    lines.join("\n")
}

pub fn energy_type(s: &str) -> Option<EnergyType> {
    Some(match s {
        "Grass" => EnergyType::Grass,
        "Fire" => EnergyType::Fire,
        "Water" => EnergyType::Water,
        "Lightning" => EnergyType::Lightning,
        "Psychic" => EnergyType::Psychic,
        "Fighting" => EnergyType::Fighting,
        "Darkness" => EnergyType::Darkness,
        "Metal" => EnergyType::Metal,
        "Dragon" => EnergyType::Dragon,
        "Colorless" => EnergyType::Colorless,
        _ => return None,
    })
}

fn parse_damage(s: Option<&str>) -> u16 {
    s.unwrap_or("")
        .trim_end_matches(['+', '×', 'x', '-'])
        .trim()
        .parse()
        .unwrap_or(0)
}

impl Catalog {
    /// Build from tcg-data records and effect definitions.
    pub fn new(records: &[CardData], defs: &[CardDef]) -> Result<Catalog, String> {
        let mut by_key: HashMap<(&str, &str), Arc<CardDef>> = HashMap::new();
        for d in defs {
            by_key.insert((d.name.as_str(), d.text.as_str()), Arc::new(d.clone()));
        }
        let mut cat = Catalog::default();
        for r in records {
            if let Some(from) = &r.evolves_from {
                cat.evolves_from.insert(r.name.clone(), from.clone());
            }
            if cat.by_id.contains_key(&r.id) {
                continue;
            }
            let info = Self::info(r, &by_key)?;
            cat.by_id.insert(r.id.clone(), cat.cards.len() as CardIdx);
            cat.cards.push(info);
        }
        Ok(cat)
    }

    fn info(r: &CardData, defs: &HashMap<(&str, &str), Arc<CardDef>>) -> Result<CardInfo, String> {
        let sub = r.subtypes.as_deref().unwrap_or(&[]);
        let has = |s: &str| sub.iter().any(|x| x == s);
        let kind = match r.supertype.as_str() {
            "Pokémon" => Kind::Pokemon {
                stage: if has("Stage 2") {
                    Stage::Stage2
                } else if has("Stage 1") {
                    Stage::Stage1
                } else {
                    Stage::Basic
                },
            },
            "Trainer" => Kind::Trainer(if has("Supporter") {
                TrainerKind::Supporter
            } else if has("Stadium") {
                TrainerKind::Stadium
            } else if has("Pokémon Tool") {
                TrainerKind::Tool
            } else {
                TrainerKind::Item
            }),
            "Energy" => Kind::Energy {
                basic: has("Basic"),
            },
            other => return Err(format!("{}: unknown supertype {other}", r.id)),
        };
        let text = effect_text(r);
        let def = defs.get(&(r.name.as_str(), text.as_str())).cloned();
        let has_text = r.abilities.iter().flatten().next().is_some()
            || r.attacks
                .iter()
                .flatten()
                .any(|a| a.text.as_deref().is_some_and(|t| !t.is_empty()))
            || (r.supertype != "Pokémon"
                && !text.is_empty()
                && kind != Kind::Energy { basic: true });
        let todos = def.as_ref().map(|d| d.todos()).unwrap_or_default();
        let opponent_pending = todos.iter().any(|t| t.1 == Needs::Opponent);
        let coverage = match &def {
            Some(_) if todos.iter().any(|t| t.1 == Needs::Any) => Coverage::Partial,
            Some(d) if d.status == Status::Implemented => Coverage::Implemented,
            Some(_) => Coverage::Provisional,
            None if !has_text => Coverage::Vanilla,
            None => Coverage::Missing,
        };
        let basic_type = match kind {
            Kind::Energy { basic: true } => r.name.split_whitespace().find_map(energy_type),
            _ => None,
        };
        Ok(CardInfo {
            id: r.id.clone(),
            name: r.name.clone(),
            kind,
            hp: r.hp.unwrap_or(0),
            ptype: r
                .types
                .as_deref()
                .and_then(|t| t.first())
                .and_then(|t| energy_type(t)),
            evolves_from: r.evolves_from.clone(),
            retreat: r.converted_retreat_cost.unwrap_or(0),
            rule_box: r.supertype == "Pokémon" && r.rules.as_ref().is_some_and(|x| !x.is_empty()),
            ex: has("ex"),
            mega: has("MEGA"),
            tera: has("Tera"),
            future: has("Future"),
            ace_spec: has("ACE SPEC"),
            // Rulebook: Mega Evolution Pokémon ex, VMAX, TAG TEAM and V-UNION
            // give up 3; ex, EX, GX, V and VSTAR give up 2.
            prize_value: if (has("MEGA") && has("ex"))
                || has("VMAX")
                || has("TAG TEAM")
                || has("V-UNION")
            {
                3
            } else if has("ex") || has("EX") || has("GX") || has("V") || has("VSTAR") {
                2
            } else {
                1
            },
            weakness: r
                .weaknesses
                .iter()
                .flatten()
                .find(|w| w.value == "×2")
                .and_then(|w| energy_type(&w.kind)),
            resistance: r.resistances.iter().flatten().find_map(|w| {
                let amount = w.value.strip_prefix('-')?.parse().ok()?;
                Some((energy_type(&w.kind)?, amount))
            }),
            energy_type: basic_type,
            attacks: r
                .attacks
                .iter()
                .flatten()
                .map(|a| AttackInfo {
                    name: a.name.clone(),
                    cost: a
                        .cost
                        .iter()
                        .flatten()
                        .filter_map(|c| energy_type(c))
                        .collect(),
                    base: parse_damage(a.damage.as_deref()),
                })
                .collect(),
            abilities: r
                .abilities
                .iter()
                .flatten()
                .map(|a| a.name.clone())
                .collect(),
            text,
            def,
            coverage,
            opponent_pending,
        })
    }

    pub fn idx(&self, id: &str) -> Option<CardIdx> {
        self.by_id.get(id).copied()
    }

    pub fn get(&self, i: CardIdx) -> &CardInfo {
        &self.cards[i as usize]
    }

    /// Parse records from a JSON array of tcg-data card objects.
    pub fn records_from_json(src: &str) -> Result<Vec<CardData>, String> {
        serde_json::from_str(src).map_err(|e| e.to_string())
    }

    /// Catalog from the bundled fixtures and definitions (tests, examples).
    pub fn fixture() -> Catalog {
        let records =
            Self::records_from_json(tcg_cards::fixtures::CARDS_JSON).expect("fixture cards");
        let defs: Vec<CardDef> = tcg_cards::definitions()
            .expect("definitions")
            .into_iter()
            .map(|(_, d)| d)
            .collect();
        Catalog::new(&records, &defs).expect("fixture catalog")
    }

    /// Load the records for `ids` (plus evolution lineage) from a tcg-data
    /// SQLite snapshot.
    #[cfg(feature = "sqlite")]
    pub fn records_from_sqlite(path: &str, ids: &[String]) -> Result<Vec<CardData>, String> {
        use rusqlite::{Connection, OpenFlags};
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        let mut by_id = db
            .prepare("select data from cards where id = ?1")
            .map_err(|e| e.to_string())?;
        let mut by_name = db
            .prepare("select data from cards where json_extract(data, '$.name') = ?1 limit 1")
            .map_err(|e| e.to_string())?;
        let mut out: Vec<CardData> = Vec::new();
        for id in ids {
            let s: String = by_id
                .query_row([id], |r| r.get(0))
                .map_err(|e| format!("{id}: {e}"))?;
            out.push(serde_json::from_str(&s).map_err(|e| format!("{id}: {e}"))?);
        }
        // Lineage: the names each evolution evolves from, two levels deep.
        for _ in 0..2 {
            let names: Vec<String> = out.iter().filter_map(|c| c.evolves_from.clone()).collect();
            for n in names {
                if out.iter().any(|c| c.name == n) {
                    continue;
                }
                if let Ok(s) = by_name.query_row([&n], |r| r.get::<_, String>(0)) {
                    out.push(serde_json::from_str(&s).map_err(|e| format!("{n}: {e}"))?);
                }
            }
        }
        Ok(out)
    }

    pub fn matches(&self, i: CardIdx, f: &Filter) -> bool {
        let c = self.get(i);
        let ok = f.supertype.is_none_or(|s| match s {
            Supertype::Pokemon => c.is_pokemon(),
            Supertype::Trainer => matches!(c.kind, Kind::Trainer(_)),
            Supertype::Energy => matches!(c.kind, Kind::Energy { .. }),
        }) && f.trainer.is_none_or(|k| c.kind == Kind::Trainer(k))
            && f.stage.is_none_or(|s| c.stage() == Some(s))
            && f.evolution
                .is_none_or(|e| c.stage().is_some_and(|s| (s != Stage::Basic) == e))
            && f.basic_energy
                .is_none_or(|b| matches!(c.kind, Kind::Energy { basic } if basic == b))
            && f.energy_type.is_none_or(|t| c.energy_type == Some(t))
            && f.pokemon_type
                .is_none_or(|t| c.is_pokemon() && c.ptype == Some(t))
            && f.max_hp.is_none_or(|h| c.is_pokemon() && c.hp <= h)
            && f.rule_box.is_none_or(|r| c.rule_box == r)
            && f.ex.is_none_or(|e| c.ex == e)
            && f.mega.is_none_or(|m| c.mega == m)
            && f.tera.is_none_or(|t| c.tera == t)
            && f.name.as_ref().is_none_or(|n| &c.name == n)
            && f.name_prefix
                .as_ref()
                .is_none_or(|n| c.name.starts_with(n.as_str()))
            && f.not_name.as_ref().is_none_or(|n| &c.name != n);
        ok && (f.any_of.is_empty() || f.any_of.iter().any(|g| self.matches(i, g)))
    }

    /// Activated, triggered, or passive ability definitions for a card.
    pub fn ability(&self, i: CardIdx, n: usize) -> Option<&tcg_effects::Ability> {
        self.get(i).def.as_ref().and_then(|d| d.abilities.get(n))
    }

    pub fn triggered(&self, i: CardIdx, t: Trigger) -> Option<usize> {
        self.get(i)
            .def
            .as_ref()
            .and_then(|d| d.abilities.iter().position(|a| a.trigger == t))
    }
}
