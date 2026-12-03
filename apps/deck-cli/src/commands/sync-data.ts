import { resolveDbPath } from '../config/loader';

export interface SyncDataOptions {
  readonly rebuild?: boolean;
  readonly source?: string;
}

/**
 * Card data is owned by pokemon-tcg-client: johto reads a @johto-ai/tcg-data
 * snapshot and never builds one. This command reports which snapshot is in use
 * and how to refresh it; `--rebuild` is kept only to explain where rebuilding moved.
 */
export async function syncDataCommand(options: SyncDataOptions): Promise<void> {
  const dbPath = (await resolveDbPath()) ?? '(not configured — MCP server default)';

  console.log(`Card database: ${dbPath}`);
  console.log('Run `johto doctor` to see the snapshot version and source commit.');

  if (options.rebuild || options.source) {
    console.log('');
    console.log('johto no longer rebuilds card data. Snapshots are built and released by');
    console.log('pokemon-tcg-client (@johto-ai/tcg-data); point JOHTO_DB_PATH at the new');
    console.log("snapshot's pokemon-data.sqlite3.db or manifest.json.");
  }
}
