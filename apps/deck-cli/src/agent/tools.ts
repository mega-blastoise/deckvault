import type { McpClient } from '../mcp/client';
import type { McpToolResult } from '../mcp/types';
import type { AgentToolDefinition } from '../providers/types';

/** Deck input accepted by the server's deck tools: exactly one of these. */
const DECK_INPUT_PROPERTIES = {
  path: {
    type: 'string',
    description: 'Absolute path to a deck TOML or JSON file'
  },
  deck: {
    type: 'object',
    description: "Inline deck {cards: [{id, quantity}]} with ids like 'me2-84'; use it to test edits",
    properties: {
      cards: {
        type: 'array',
        items: {
          type: 'object',
          required: ['id', 'quantity'],
          properties: { id: { type: 'string' }, quantity: { type: 'integer' } }
        }
      }
    },
    required: ['cards']
  },
  decklist: { type: 'string', description: 'Pasted PTCGL / RK9 list text' }
} as const;

export const AGENT_TOOLS: readonly AgentToolDefinition[] = [
  {
    name: 'search_cards',
    description:
      'Search Pokemon TCG cards by name, type, supertype, rarity, HP range, or set.',
    parameters: {
      type: 'object',
      properties: {
        query: { type: 'string', description: 'Text search on card name or ID' },
        type: {
          type: 'string',
          description: 'Filter by Pokemon type (Fire, Water, etc.)'
        },
        supertype: {
          type: 'string',
          description: "Filter by supertype ('Pokémon', 'Trainer', 'Energy')"
        },
        rarity: { type: 'string', description: 'Filter by rarity' },
        set_id: { type: 'string', description: 'Filter by set ID' },
        hp_min: { type: 'integer', description: 'Minimum HP' },
        hp_max: { type: 'integer', description: 'Maximum HP' },
        limit: { type: 'integer', description: 'Max results (default 10, max 50)' },
        standard_only: {
          type: 'boolean',
          description: 'Restrict to Standard-legal cards (H/I/J marks). Default false.'
        },
        format: {
          type: 'string',
          description: 'Response format: "text" (default, markdown) or "json" (card objects).'
        }
      }
    }
  },
  {
    name: 'get_card_by_id',
    description: 'Get full details for a specific card by its ID (e.g. "sv3-125").',
    parameters: {
      type: 'object',
      required: ['id'],
      properties: {
        id: { type: 'string', description: 'Card ID' }
      }
    }
  },
  {
    name: 'compare_cards',
    description: 'Side-by-side comparison of two cards by ID.',
    parameters: {
      type: 'object',
      required: ['card_id_1', 'card_id_2'],
      properties: {
        card_id_1: { type: 'string' },
        card_id_2: { type: 'string' }
      }
    }
  },
  {
    name: 'analyze_deck_probability',
    description:
      'Compute hypergeometric opening-hand probabilities and prize risk for every card ' +
      'in a deck. Returns p(at least 1 in opening 7), p(prized), and a turn 1–4 draw curve ' +
      'per card. Use this when asked about consistency, copy counts, or singleton risk.',
    parameters: {
      type: 'object',
      properties: {
        ...DECK_INPUT_PROPERTIES,
        spotlight: {
          type: 'array',
          items: { type: 'string' },
          description: 'Card IDs to highlight in output'
        }
      }
    }
  },
  {
    name: 'validate_deck',
    description:
      'Validate a deck for current Standard (H/I/J): 60 cards, 4 copies per name, ' +
      '1+ Basic Pokémon, at most 1 ACE SPEC / Radiant, regulation marks with the reprint rule. ' +
      'Pass an inline `deck` to check a proposed swap before recommending it.',
    parameters: { type: 'object', properties: DECK_INPUT_PROPERTIES }
  },
  {
    name: 'import_decklist',
    description:
      'Resolve a pasted Pokémon TCG Live / RK9 decklist to card IDs. Returns per-line ' +
      'resolution and problems, the resolved inline deck, and a validation report.',
    parameters: {
      type: 'object',
      required: ['decklist'],
      properties: {
        decklist: { type: 'string', description: 'The pasted list text' },
        name: { type: 'string', description: 'Optional deck name' }
      }
    }
  }
];

export interface DispatchResult {
  readonly output: string;
  readonly isError: boolean;
}

export async function dispatchTool(
  name: string,
  input: Record<string, unknown>,
  mcp: McpClient
): Promise<DispatchResult> {
  try {
    const result = (await mcp.callTool(name, input)) as McpToolResult;
    const text = result.content.find((c) => c.type === 'text')?.text ?? '(no output)';
    return { output: text, isError: result.isError === true };
  } catch (err) {
    return {
      output: `Tool error: ${err instanceof Error ? err.message : String(err)}`,
      isError: true
    };
  }
}
