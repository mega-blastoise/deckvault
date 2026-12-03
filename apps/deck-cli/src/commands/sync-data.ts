import { existsSync } from 'node:fs';
import { Database } from 'bun:sqlite';

import { resolveDbPath } from '../config/loader';

export interface SyncDataOptions {
  readonly rebuild?: boolean;
  readonly source?: string;
}

/** Read the snapshot's data version and source commit, or explain why it can't. */
function describeSnapshot(dbPath: string): string {
  if (!existsSync(dbPath)) return 'file not found';
  try {
    const db = new Database(dbPath, { readonly: true });
    try {
      const row = db
        .query("SELECT value FROM snapshot_metadata WHERE key = 'identity'")
        .get() as { value: string } | null;
      if (!row) return 'not a @johto-ai/tcg-data snapshot';
      const identity = JSON.parse(row.value) as {
        dataVersion?: string;
        source?: { commit?: string };
      };
      return `@johto-ai/tcg-data ${identity.dataVersion ?? '?'} (source ${identity.source?.commit?.slice(0, 7) ?? '?'})`;
    } finally {
      db.close();
    }
  } catch {
    return 'not a @johto-ai/tcg-data snapshot';
  }
}

/**
 * Card data is the @johto-ai/tcg-data snapshot published to npm by
 * pokemon-tcg-client. johto never builds or downloads it itself: it installs
 * with @johto-ai/cli, so updating the CLI's dependencies updates the data.
 * `--rebuild`/`--source` are still accepted only to explain where rebuilding moved.
 */
export async function syncDataCommand(options: SyncDataOptions): Promise<void> {
  const dbPath = await resolveDbPath();

  if (dbPath) console.log(`Card database: ${dbPath}\n  ${describeSnapshot(dbPath)}`);
  else console.log('Card database: (not configured — MCP server default)');

  console.log('');
  console.log('To update card data:');
  console.log('  npm install:   npm update -g @johto-ai/cli');
  console.log('  curl install:  re-run the installer (JOHTO_DATA_TAG selects the tcg-data dist-tag)');
  console.log('  Docker:        pull a newer ghcr.io/mega-blastoise/johto image');

  if (options.rebuild || options.source) {
    console.log('');
    console.log('johto no longer rebuilds card data. Snapshots are built and published by');
    console.log('pokemon-tcg-client as @johto-ai/tcg-data.');
  }
}
