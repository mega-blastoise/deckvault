import type { McpClient } from '../mcp/client';
import type { McpToolResult } from '../mcp/types';

export interface ParsedLine {
  readonly quantity: number;
  readonly name: string;
  /** PTCGO set abbreviation as written, e.g. "DRI". */
  readonly setCode: string;
  readonly number: string;
}

export interface ResolvedLine extends ParsedLine {
  readonly cardId: string | null;
  readonly resolvedName: string | null;
  readonly regulationMark: string | null;
  readonly problem: string | null;
}

export interface ImportResult {
  readonly lines: readonly ResolvedLine[];
  readonly totalCards: number;
  readonly unresolved: number;
}

function textOf(result: McpToolResult): string | null {
  return result.content.find((c) => c.type === 'text')?.text ?? null;
}

/**
 * Resolves a pasted decklist (PTCGL export or RK9 list) to card ids via the MCP
 * server's `import_decklist` tool. Every non-header line comes back, resolved or
 * with a per-line `problem`, rather than failing the whole import.
 */
export async function resolveDecklist(
  text: string,
  mcp: McpClient
): Promise<ImportResult> {
  // The MCP server owns decklist import (PTCGL + RK9, shared set codes such as
  // "30C", promos, name-only lines, no silently dropped lines), so the CLI, the
  // browser deck manager and MCP harnesses all resolve lists identically.
  const result = (await mcp.callTool('import_decklist', { decklist: text })) as McpToolResult;
  const body = textOf(result);
  if (result.isError || !body) {
    throw new Error(body ?? 'import_decklist returned no content');
  }
  const imported = JSON.parse(body) as {
    lines: {
      quantity: number;
      name: string;
      setCode: string | null;
      number: string | null;
      cardId: string | null;
      resolvedName: string | null;
      regulationMark: string | null;
      problem: string | null;
      warning: string | null;
    }[];
    totalCards: number;
    unresolvedLines: number;
  };
  return {
    lines: imported.lines.map((l) => ({
      quantity: l.quantity,
      name: l.name,
      setCode: l.setCode ?? '',
      number: l.number ?? '',
      cardId: l.cardId,
      resolvedName: l.resolvedName,
      regulationMark: l.regulationMark,
      problem: l.problem ?? l.warning
    })),
    totalCards: imported.totalCards,
    unresolved: imported.unresolvedLines
  };
}
