#!/usr/bin/env python3
"""Cut the integration-test fixture from a real @johto-ai/tcg-data snapshot.

Usage:
    python3 -I tests/fixtures/build_fixture.py <snapshot pokemon-data.sqlite3.db>

Writes tests/fixtures/tcg-data-mini.sqlite3.db: the snapshot's own schema (DDL copied
verbatim), every set, the snapshot identity, and only the cards the tests need, i.e.
every printing of each name below (so reprint and standard-only behaviour is real)
plus a few explicit IDs. Re-run when the snapshot schema changes.
"""
import os
import sqlite3
import sys

NAMES = [
    "charizard",
    "rare candy",
    "basic fire energy",
    "double full heal",
    "awakening drum",
    "hero's cape",
    "mega kangaskhan ex",
    "budew",
    "mew ex",
    "boss's orders",
    "boss's orders (ghetsis)",
]
IDS = ["ex2-86", "ex2-88", "me1-125", "me1-175", "sv5-141", "sv5-152", "sve-2"]

def main() -> None:
    src = sys.argv[1]
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "tcg-data-mini.sqlite3.db")
    if os.path.exists(out):
        os.remove(out)
    dst = sqlite3.connect(out)
    dst.execute(f"ATTACH DATABASE 'file:{src}?mode=ro&immutable=1' AS snap")
    for (sql,) in dst.execute(
        "SELECT sql FROM snap.sqlite_master WHERE type IN ('table','index') AND sql IS NOT NULL "
        "ORDER BY type DESC"
    ).fetchall():
        dst.execute(sql)
    dst.execute("INSERT INTO snapshot_metadata SELECT * FROM snap.snapshot_metadata")
    dst.execute("INSERT INTO sets SELECT * FROM snap.sets")
    marks = ",".join("?" * len(NAMES))
    ids = ",".join("?" * len(IDS))
    dst.execute(
        f"INSERT INTO cards SELECT * FROM snap.cards "
        f"WHERE normalized_name IN ({marks}) OR id IN ({ids})",
        NAMES + IDS,
    )
    dst.commit()
    dst.execute("DETACH DATABASE snap")
    dst.execute("VACUUM")
    n = dst.execute("SELECT COUNT(*) FROM cards").fetchone()[0]
    dst.close()
    print(f"{out}: {n} cards, {os.path.getsize(out) // 1024} KiB")

if __name__ == "__main__":
    main()
