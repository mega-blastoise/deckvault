import cac from 'cac';

import { resolveMcpServerPath } from './config/loader';
import { VERSION } from './version';

export async function resolveDefaultMcpPath(): Promise<string> {
  const fromConfig = await resolveMcpServerPath();
  if (fromConfig) return fromConfig;

  if (import.meta.url.startsWith('file://')) {
    const root = new URL('../../..', import.meta.url).pathname;
    return `${root}/apps/mcp-server/target/release/pokemon-mcp-server`;
  }

  throw new Error(
    'JOHTO_MCP_SERVER_PATH is not set and no monorepo-relative fallback is available. ' +
    'This is unexpected — run `johto doctor` to diagnose.'
  );
}

export function cli() {
  const cli = cac('johto');

  cli.command('run', 'Start a deck refinement session')
    .option('-d, --deck <path>', 'Deck file (.toml or .json). Repeatable.')
    .option('--provider <name>', 'anthropic | openai | ollama | llamacpp')
    .option('--model <name>', 'Model to use (overrides config)')
    .option('--base-url <url>', 'Provider endpoint (overrides config)')
    .option('--show-reasoning', 'Stream the model\'s reasoning trace')
    .option('--no-tui', 'Force plain streaming output instead of the full-screen TUI')
    .option('--browser', 'Alias for `johto decks`')
    .option('--dry-run', 'Print system prompt and exit')
    .option('--stats', 'Print probability table before REPL')
    .option('--spotlight <id>', 'Highlight card in stats. Repeatable.')
    .option('--mcp-server <path>', 'Path to pokemon-mcp-server binary')
    .option('--browser-port <port>', 'Port for browser mode (default: random)')
    .action(async (options) => {
      try {
        const { runCommand } = await import('./commands/run');
        await runCommand(options);
      } catch (err) {
        console.error('Fatal error:', err instanceof Error ? err.message : String(err));
        process.exit(1);
      }
    });

  cli.command('decks', 'Open the deck manager in your browser')
    .option('-d, --deck <path>', 'Open straight to this deck')
    .option('--port <port>', 'Port to serve on (default: random)')
    .option('--mcp-server <path>', 'Path to pokemon-mcp-server binary')
    .option('--no-open', 'Print the URL instead of launching a browser')
    .action(async (options) => {
      try {
        const { decksCommand } = await import('./commands/decks');
        await decksCommand(options);
      } catch (err) {
        console.error('Fatal error:', err instanceof Error ? err.message : String(err));
        process.exit(1);
      }
    });

  cli.command('init', 'Interactive first-run setup wizard')
    .action(async () => {
      try {
        const { initCommand } = await import('./commands/init');
        await initCommand();
      } catch (err) {
        console.error('Fatal error:', err instanceof Error ? err.message : String(err));
        process.exit(1);
      }
    });

  cli.command('sync-data', 'Show the card data snapshot and how to update it')
    .option('--rebuild', 'Retired: card data is published as @johto-ai/tcg-data')
    .option('--source <dir>', 'Retired: card data is published as @johto-ai/tcg-data')
    .action(async (options) => {
      try {
        const { syncDataCommand } = await import('./commands/sync-data');
        await syncDataCommand(options);
      } catch (err) {
        console.error('Fatal error:', err instanceof Error ? err.message : String(err));
        process.exit(1);
      }
    });

  cli.command('doctor', 'Diagnose install — binaries, DB, API key, network')
    .action(async () => {
      try {
        const { doctorCommand } = await import('./commands/doctor');
        await doctorCommand();
      } catch (err) {
        console.error('Fatal error:', err instanceof Error ? err.message : String(err));
        process.exit(1);
      }
    });

  cli.command('auth <action> [...args]', 'Auth management: set <provider> <key> | show')
    .action(async (action: string, args: string[]) => {
      try {
        const { authCommand } = await import('./commands/auth');
        if (action === 'set') {
          const provider = args[0];
          const key = args[1];
          if (!provider || !key) {
            console.error('Usage: johto auth set <provider> <key>');
            process.exit(1);
          }
          await authCommand.set(provider, key);
        } else if (action === 'show') {
          await authCommand.show();
        } else {
          console.error(`Unknown auth action: "${action}". Use "set" or "show".`);
          process.exit(1);
        }
      } catch (err) {
        console.error('Fatal error:', err instanceof Error ? err.message : String(err));
        process.exit(1);
      }
    });

  cli.command('', 'Default: run')
    .option('-d, --deck <path>', '')
    .option('--provider <name>', '')
    .option('--model <name>', '')
    .option('--base-url <url>', '')
    .option('--show-reasoning', '')
    .option('--browser', '')
    .option('--dry-run', '')
    .option('--stats', '')
    .option('--spotlight <id>', '')
    .option('--mcp-server <path>', '')
    .option('--browser-port <port>', '')
    .action(async (options) => {
      try {
        if (process.argv.length <= 2) {
          cli.outputHelp();
          return;
        }
        const { runCommand } = await import('./commands/run');
        await runCommand(options);
      } catch (err) {
        console.error('Fatal error:', err instanceof Error ? err.message : String(err));
        process.exit(1);
      }
    });

  cli.help();
  cli.version(VERSION);
  return cli;
}
