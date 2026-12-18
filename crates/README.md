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

## Adding a card

1. Print its skeleton: `cargo run --manifest-path crates/Cargo.toml --bin card-skeleton -- <tcg-data id>`.
   The `text` must match exactly; reprints with the same text share the file.
2. Write the definition in `tcg-cards/cards/<card>.toml` with `status = "provisional"`.
3. Add tests to `tcg-rules/tests/cards.rs` from the card text, built with `testing::Board`.
4. A person reviews the tests against the card text, then sets `status = "implemented"`.
