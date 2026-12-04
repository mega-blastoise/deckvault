import type { EnrichedDeck, EnrichedDeckCard } from '../deck/types';

import type { McpClient } from '../mcp/client';

/**
 * Coaching rules live in the MCP server (apps/mcp-server/prompts/deck-coach.md,
 * served as the `deck_coach` prompt) so the CLI and any MCP harness share one copy.
 */
export const COACH_PROMPT_NAME = 'deck_coach';

export async function loadCoachRules(mcp: McpClient): Promise<string> {
  return mcp.getPrompt(COACH_PROMPT_NAME);
}

export function renderCard(entry: EnrichedDeckCard): string {
  const { quantity, card, id } = entry;
  if (!card) return `  ${quantity}x [UNKNOWN CARD: ${id}]`;

  const mark = card.regulationMark ?? 'unknown';
  const lines: string[] = [
    `  ${quantity}x ${card.name} (${id}) [Mark: ${mark}]`,
  ];

  if (card.supertype === 'Pokémon') {
    const types = card.types.join('/') || '—';
    const subtypes = card.subtypes.join(', ') || '—';
    lines.push(`     HP: ${card.hp ?? '—'} | Types: ${types} | ${subtypes}`);
    for (const ability of card.abilities) {
      lines.push(`     Ability — ${ability.name}: ${ability.text ?? ''}`);
    }
    for (const attack of card.attacks) {
      const cost = `[${attack.cost.join('')}]`;
      lines.push(`     ${cost} ${attack.name} — ${attack.damage || '—'}`);
    }
  }

  return lines.join('\n');
}

export function renderDeck(deck: EnrichedDeck): string {
  const pokemon = deck.cards.filter((c) => c.card?.supertype === 'Pokémon');
  const trainers = deck.cards.filter((c) => c.card?.supertype === 'Trainer');
  const energy = deck.cards.filter((c) => c.card?.supertype === 'Energy');
  const unknown = deck.cards.filter((c) => !c.card);

  const pokemonTotal = pokemon.reduce((n, c) => n + c.quantity, 0);
  const trainerTotal = trainers.reduce((n, c) => n + c.quantity, 0);
  const energyTotal = energy.reduce((n, c) => n + c.quantity, 0);

  const marks = deck.regulationMarks.join(', ');
  const notesLine = deck.meta?.['notes'] ? `Notes: ${deck.meta['notes']}\n` : '';
  const verLine = deck.meta?.['version'] ? `Version: ${deck.meta['version']}\n` : '';

  const sections: string[] = [
    `## Loaded Deck: ${deck.name}`,
    `Format: ${deck.format} | Regulation marks declared: ${marks}`,
    `Total cards: ${deck.totalCards}`,
    verLine + notesLine,
    `### Pokémon (${pokemonTotal} cards)`,
    ...pokemon.map(renderCard),
    '',
    `### Trainers (${trainerTotal} cards)`,
    ...trainers.map((c) => {
      if (!c.card) return `  ${c.quantity}x [UNKNOWN: ${c.id}]`;
      const subtype = c.card.subtypes.join(', ') || c.card.supertype;
      const mark = c.card.regulationMark ?? 'unknown';
      return `  ${c.quantity}x ${c.card.name} (${c.id}) [${subtype}] [Mark: ${mark}]`;
    }),
    '',
    `### Energy (${energyTotal} cards)`,
    ...energy.map((c) => {
      if (!c.card) return `  ${c.quantity}x [UNKNOWN: ${c.id}]`;
      const mark = c.card.regulationMark ?? 'unknown';
      return `  ${c.quantity}x ${c.card.name} (${c.id}) [Mark: ${mark}]`;
    }),
  ];

  if (unknown.length > 0) {
    sections.push('', '### Cards not found in database (verify IDs)');
    sections.push(...unknown.map((c) => `  ${c.quantity}x ${c.id}`));
  }

  return sections.join('\n');
}

export function buildSystemPrompt(coachRules: string, decks: readonly EnrichedDeck[]): string {
  const sessionParts: string[] = ['---', '## Session Context', ''];

  if (decks.length > 1) {
    sessionParts.push('### Decks loaded this session');
    for (const d of decks) sessionParts.push(`- ${d.name}`);
    sessionParts.push('');
  }

  for (const deck of decks) {
    sessionParts.push(renderDeck(deck));
    sessionParts.push('');
  }

  return coachRules.trimEnd() + '\n\n' + sessionParts.join('\n');
}
