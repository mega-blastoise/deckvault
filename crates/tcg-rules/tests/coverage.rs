//! Every definition must cover at least one real printing, so a typo in its
//! text can't leave a card silently unimplemented.

use tcg_rules::testing::catalog;
use tcg_rules::Coverage;

#[test]
fn every_definition_matches_a_fixture_printing() {
    let cat = catalog();
    for (file, def) in tcg_cards::definitions().unwrap() {
        let used = cat.cards.iter().any(|c| {
            c.def
                .as_ref()
                .is_some_and(|d| d.name == def.name && d.text == def.text)
        });
        assert!(
            used,
            "cards/{file}.toml matches no printing: its name or text differs from tcg-data"
        );
    }
}

#[test]
fn coverage_levels() {
    let cat = catalog();
    let level = |id: &str| cat.get(cat.idx(id).unwrap()).coverage;
    assert_eq!(level("swsh12pt5-156"), Coverage::Vanilla, "Basic Energy");
    assert_eq!(level("me2pt5-158"), Coverage::Vanilla, "Dreepy has no text");
    assert_eq!(level("me1-131"), Coverage::Provisional, "Ultra Ball");
    assert_eq!(
        level("me2pt5-264"),
        Coverage::Provisional,
        "Ultra Ball reprint"
    );
    assert_eq!(
        level("sv6-25"),
        Coverage::Provisional,
        "Teal Mask Ogerpon ex: Myriad Leaf Shower implemented in Phase 2"
    );
    assert_eq!(level("sv6-149"), Coverage::Provisional, "Festival Grounds");
    assert_eq!(level("me1-54"), Coverage::Missing, "Abra: no definition");
}
