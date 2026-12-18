# Game engine

The Rust game engine described in [docs/engine/DESIGN.md](../docs/engine/DESIGN.md).
Phase 0 results are in [docs/engine/PHASE0.md](../docs/engine/PHASE0.md).

| Crate         | What it is                                                         |
| ------------- | ------------------------------------------------------------------ |
| `tcg-effects` | The effect language: card definitions as checked data              |
| `tcg-cards`   | Card definitions (`cards/*.toml`) and test fixtures                |
| `tcg-rules`   | Rules core: catalog, state, turn structure, decisions, interpreter |
| `tcg-sim`     | Players, goldfish simulation, coverage; the `goldfish` command     |

```sh
cargo test --manifest-path crates/Cargo.toml --release
cargo run --release --manifest-path crates/Cargo.toml --bin goldfish -- \
  --deck crates/tcg-cards/fixtures/decks/dragapult-ex.txt --goal "in_play:Dragapult ex"
```

Add `--plan <file>` to play by a deck plan, `--trace N` to see every
decision of one game, and `--compare <file>` to compare two lists on the same
shuffles. The plan format is in
[docs/engine/PHASE1.md](../docs/engine/PHASE1.md).

## Adding a card

1. Print its skeleton: `cargo run --manifest-path crates/Cargo.toml --bin card-skeleton -- <tcg-data id>`.
   The `text` must match exactly; reprints with the same text share the file.
2. Write tests in `tcg-rules/tests/` from the card text alone, built with `testing::Board`,
   before writing the definition.
3. Write the definition in `tcg-cards/cards/<card>.toml` with `status = "provisional"`.
   Text that only acts on the opponent is a `todo` with `needs = "opponent"`.
4. A person reviews the tests against the card text, then sets `status = "implemented"`.
