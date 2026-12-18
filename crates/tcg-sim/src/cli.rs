//! Helpers shared by the command-line tools.

use tcg_rules::{CardIdx, Catalog};

/// A decklist file: one `<quantity> <card id>` per line; `#` comments.
pub fn read_list(path: &str) -> Vec<(usize, String)> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (q, id) = l.split_once(' ').expect("quantity id");
            (q.parse().unwrap(), id.trim().to_string())
        })
        .collect()
}

/// The 60 cards of a decklist, as catalog indices.
pub fn expand(cat: &Catalog, lines: &[(usize, String)]) -> Vec<CardIdx> {
    let deck: Vec<CardIdx> = lines
        .iter()
        .flat_map(|(q, id)| {
            std::iter::repeat_n(cat.idx(id).unwrap_or_else(|| panic!("unknown {id}")), *q)
        })
        .collect();
    assert_eq!(deck.len(), 60, "deck has {} cards", deck.len());
    deck
}

/// The value after flag `k`, if given.
pub fn arg(args: &[String], k: &str) -> Option<String> {
    args.iter()
        .position(|a| a == k)
        .and_then(|i| args.get(i + 1).cloned())
}

/// Wilson 95% interval for `k` successes in `n` trials.
pub fn wilson(k: usize, n: usize) -> (f64, f64) {
    let (k, n, z) = (k as f64, n as f64, 1.96f64);
    let p = k / n;
    let d = 1.0 + z * z / n;
    let c = (p + z * z / (2.0 * n)) / d;
    let h = z * ((p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt()) / d;
    (c - h, c + h)
}
