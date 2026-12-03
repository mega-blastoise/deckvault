import { homedir } from 'node:os';
import { join, dirname, isAbsolute } from 'node:path';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { parse, stringify } from 'smol-toml';
import * as z from 'zod/mini';

import { JohtoConfigurationSchema } from './types';
import type { JohtoConfig } from './types';
import { MalformedJohtoConfig } from './error';

function validateConfig(raw: unknown): JohtoConfig {
  const config = z.safeParse(JohtoConfigurationSchema, raw);
  if (config.success) {
    return config.data;
  }
  throw new MalformedJohtoConfig(config.error);
}

export function getConfigPath(): string {
  const xdg = process.env['XDG_CONFIG_HOME'];
  const base = xdg ?? join(homedir(), '.config');
  return join(base, 'johto', 'config.toml');
}

export async function loadConfig(): Promise<JohtoConfig> {
  const path = getConfigPath();
  try {
    const raw = await readFile(path, 'utf-8');
    return validateConfig(parse(raw));
  } catch (err) {
    if (err instanceof MalformedJohtoConfig) {
      console.error(err.message);
    }
    return {};
  }
}

export async function saveConfig(config: JohtoConfig): Promise<void> {
  const path = getConfigPath();
  await mkdir(dirname(path), { recursive: true });
  const toml = stringify(config as Record<string, unknown>);
  await writeFile(path, toml, 'utf-8');
}

/**
 * Resolve the @johto-ai/tcg-data SQLite snapshot the MCP server should read.
 *
 * `JOHTO_DB_PATH` (or `paths.card_data` in config) may point at either the
 * `pokemon-data.sqlite3.db` file itself or the snapshot's `manifest.json`, in
 * which case `database.path` is resolved relative to the manifest.
 */
export async function resolveDbPath(): Promise<string | undefined> {
  const configured = process.env['JOHTO_DB_PATH'] ?? (await loadConfig()).paths?.card_data;
  if (!configured) return undefined;
  return configured.endsWith('.json') ? resolveManifestDatabase(configured) : configured;
}

async function resolveManifestDatabase(manifestPath: string): Promise<string> {
  try {
    const manifest = JSON.parse(await readFile(manifestPath, 'utf-8')) as {
      database?: { path?: string };
    };
    const relative = manifest.database?.path;
    if (typeof relative === 'string' && relative.length > 0) {
      return isAbsolute(relative) ? relative : join(dirname(manifestPath), relative);
    }
  } catch {
    // Fall through: callers report a missing/invalid database at this path.
  }
  return manifestPath;
}

export async function resolveMcpServerPath(): Promise<string | undefined> {
  const envPath = process.env['JOHTO_MCP_SERVER_PATH'];
  if (envPath) return envPath;

  const config = await loadConfig();
  return config.paths?.mcp_server;
}
