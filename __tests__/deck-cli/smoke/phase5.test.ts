/**
 * Phase 5 — Browser mode HTTP server (SPEC_05)
 *
 * Starts the CLI in browser mode (`run --browser`), verifies the HTTP server responds
 * correctly, then shuts it down. Each describe block manages its own server
 * instance so tests are isolated.
 *
 * Requires both binaries to be built and the database to be present.
 */

import { describe, test, expect, beforeAll, afterAll } from 'bun:test';
import {
  startBrowserServer,
  CLI_AVAILABLE,
  MCP_AVAILABLE,
  DB_AVAILABLE,
  DECK_PATH,
  type BrowserHandle,
} from './helpers';

const skip = !CLI_AVAILABLE || !MCP_AVAILABLE || !DB_AVAILABLE;
const skipReason = [
  !CLI_AVAILABLE && 'CLI binary missing (bun run build in apps/deck-cli)',
  !MCP_AVAILABLE && 'MCP binary missing (cargo build --release in apps/mcp-server)',
  !DB_AVAILABLE  && 'no @johto-ai/tcg-data snapshot (run bun install, or set DATABASE_PATH)',
].filter(Boolean).join('; ');

// ── No-deck browser mode ──────────────────────────────────────────────────────

describe.skipIf(skip)(
  `Phase 5 — Browser mode (no deck)${skip ? ` (SKIP: ${skipReason})` : ''}`,
  () => {
    let server: BrowserHandle;

    beforeAll(async () => {
      server = await startBrowserServer();
    });

    afterAll(() => {
      server?.stop();
    });

    test('server starts and binds a port > 0', () => {
      expect(server.port).toBeGreaterThan(0);
    });

    test('GET / returns 200 with HTML content', async () => {
      const res = await fetch(`http://localhost:${server.port}/`);
      expect(res.status).toBe(200);
      expect(res.headers.get('content-type')).toContain('text/html');
    });

    // The deck manager dashboard is a client-rendered React app: GET / serves a
    // shell that mounts #root, loads /app.js + /app.css, and bootstraps __JOHTO__.

    test('GET / serves the app shell (#root + /app.js)', async () => {
      const html = await fetch(`http://localhost:${server.port}/`).then((r) => r.text());
      expect(html).toContain('id="root"');
      expect(html).toContain('src="/app.js"');
    });

    test('GET / bootstraps __JOHTO__ with the decks directory', async () => {
      const html = await fetch(`http://localhost:${server.port}/`).then((r) => r.text());
      expect(html).toMatch(/__JOHTO__\s*=\s*\{[^}]*"decksDir"/);
    });

    test('GET /app.js serves the client bundle', async () => {
      const res = await fetch(`http://localhost:${server.port}/app.js`);
      expect(res.status).toBe(200);
      expect(res.headers.get('content-type')).toContain('javascript');
      expect((await res.text()).length).toBeGreaterThan(1000);
    });

    test('GET /app.css serves the stylesheet', async () => {
      const res = await fetch(`http://localhost:${server.port}/app.css`);
      expect(res.status).toBe(200);
      expect(res.headers.get('content-type')).toContain('text/css');
    });

    test('GET /unknown returns 404', async () => {
      const res = await fetch(`http://localhost:${server.port}/unknown-path`);
      expect(res.status).toBe(404);
    });

    test('GET /api/search?query=gardevoir returns matching cards as JSON', async () => {
      // Query params are forwarded to the MCP search_cards tool as arguments
      // (format=json is forced). The parameter is `query`, as the app sends it;
      // an unknown name such as `q` is ignored by the tool, not rejected.
      const res = await fetch(
        `http://localhost:${server.port}/api/search?query=gardevoir&limit=3`
      );
      expect(res.status).toBe(200);
      const cards = (await res.json()) as { name: string }[];
      expect(cards.length).toBeGreaterThan(0);
      for (const card of cards) expect(card.name.toLowerCase()).toContain('gardevoir');
    });

    test('GET /api/card/me1-60 returns card data for Mega Gardevoir ex', async () => {
      const res = await fetch(`http://localhost:${server.port}/api/card/me1-60`);
      expect(res.status).toBe(200);
      const card = await res.json();
      expect(card).not.toBeNull();
      expect(card.name).toContain('Gardevoir');
    });

    test('GET /api/card/:id for a non-existent ID returns an error body', async () => {
      const res = await fetch(`http://localhost:${server.port}/api/card/zz-999`);
      // Server proxies MCP error — may be 200 with error JSON or 500
      const body = await res.text();
      expect(body.length).toBeGreaterThan(0);
    });
  }
);

// ── Deck-loaded browser mode ──────────────────────────────────────────────────

describe.skipIf(skip)(
  `Phase 5 — Browser mode (with deck)${skip ? ` (SKIP: ${skipReason})` : ''}`,
  () => {
    let server: BrowserHandle;

    beforeAll(async () => {
      server = await startBrowserServer(['--deck', DECK_PATH]);
    });

    afterAll(() => {
      server?.stop();
    });

    // The page no longer embeds the deck (the __DECK_CONTEXT__ / __STATIC_PROMPT__ /
    // __INITIAL_CTX__ globals went with the Chrome AI provider). It bootstraps the
    // --deck slug and the app loads the deck through /api/decks/:slug.
    test('GET / bootstraps __JOHTO__ with the --deck slug as initialSlug', async () => {
      const html = await fetch(`http://localhost:${server.port}/`).then((r) => r.text());
      expect(html).toMatch(/__JOHTO__\s*=\s*\{[^}]*"initialSlug":"example"/);
    });
  }
);
