//! Print a definition skeleton (name and normalized text) for fixture card ids.
//! Usage: card-skeleton <tcg-data id>...
fn main() {
    let records = tcg_rules::Catalog::records_from_json(tcg_cards::fixtures::CARDS_JSON).unwrap();
    for id in std::env::args().skip(1) {
        let r = records
            .iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("{id} not in fixtures"));
        println!(
            "# {id}\nname = {:?}\ntext = '''\n{}'''\n",
            r.name,
            tcg_rules::catalog::effect_text(r)
        );
    }
}
