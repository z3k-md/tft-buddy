// The game's tooltip text (`planner_gamedata`, src-tauri/src/data/gamedata.rs; trimmed by
// crates/link/src/gamedata.rs): trait descriptions and tier effects, champion roles and unlock
// conditions, what items give and do, kept current with the live patch. The text is the game's own
// templates, filled in here (template.ts).
import type { Catalog, GameData, ItemText, TraitEffect, TraitText, UnitText } from '../../contract';
import { render, withItemValues, type Span } from './template';

/** A trait's real tiers: the export pads some with a zero-unit placeholder. */
function tiersOf(t: TraitText): TraitEffect[] {
  return t.effects.filter((e) => e.min_units > 0);
}

/** A trait's breakpoints in its text: each tier's unit count, once, ascending. */
function tierCounts(t: TraitText): number[] {
  return [...new Set(tiersOf(t).map((e) => e.min_units))].sort((a, b) => a - b);
}

/** Riot's effect styles as the planner's: 1 bronze, 2 silver, 3 unique, 4 gold, 5 prismatic. */
const STYLE_OF_RIOT: Record<number, number> = { 1: 1, 2: 2, 3: 2, 4: 4, 5: 5, 6: 3 };

/** The spans between line breaks. */
function paragraphs(spans: readonly Span[]): Span[][] {
  const all: Span[][] = [[]];
  for (const s of spans) {
    if (s.kind === 'br') all.push([]);
    else all[all.length - 1].push(s);
  }
  return all.filter((p) => p.length);
}

export class GameText {
  private traits = new Map<string, TraitText>();
  private units = new Map<string, UnitText>();
  private items = new Map<string, ItemText>();
  /** The champions the game keeps locked until a condition is met, by id. */
  readonly unlockable: ReadonlySet<string>;

  constructor(readonly data: GameData) {
    for (const t of data.traits) this.traits.set(t.id, t);
    for (const u of data.units) this.units.set(u.id, u);
    for (const i of data.items ?? []) this.items.set(i.id, i);
    this.unlockable = new Set(data.units.filter((u) => u.unlock).map((u) => u.id));
  }

  /** What a trait's tooltip says: its text, its tiers and what goes under them. */
  trait(id: string) {
    const t = this.traits.get(id);
    if (!t) return null;
    const ctx = { curves: t.curves, attributes: t.attributes };
    const tiers = tiersOf(t);
    const mins = tierCounts(t);
    return {
      desc: render(t.desc, ctx),
      effects: tiers.map((e) => ({
        min: e.min_units,
        // A tier's values sit in its column, the tier's rank, unless the template names one.
        text: render(e.desc, {
          ...ctx,
          variables: e.variables,
          column: mins.indexOf(e.min_units) + 1,
        }),
        // One of several at the same count whose higher style needs more than the count (a prismatic
        // version, or the record side not picked): never lit from the count alone.
        conditional: tiers.some((o) => o.min_units === e.min_units && o.style < e.style),
      })),
      post: render(t.post_desc ?? '', ctx),
    };
  }

  /** The game's style for a trait at a count (the tier it reaches), when the text has it. */
  styleAt(id: string, count: number): number | null {
    const t = this.traits.get(id);
    if (!t) return null;
    // The highest tier the count reaches; of its alternatives the plainest, since a prismatic
    // version needs more than the count.
    const reached = tiersOf(t).filter((e) => e.min_units <= count);
    if (!reached.length) return null;
    const top = Math.max(...reached.map((e) => e.min_units));
    const riot = Math.min(...reached.filter((e) => e.min_units === top).map((e) => e.style));
    return STYLE_OF_RIOT[riot] ?? null;
  }

  /** A trait's breakpoints as the live patch has them: its tiers' counts, ascending. Null when
   * the text has no tiers for it (the catalog's stand). */
  breakpoints(id: string): number[] | null {
    const t = this.traits.get(id);
    const mins = t ? tierCounts(t) : [];
    return mins.length ? mins : null;
  }

  /** What an item gives, and what it does, a paragraph each. */
  item(id: string) {
    const i = this.items.get(id);
    if (!i) return null;
    const fill = (template = '') =>
      render(withItemValues(template, i.attributes), { curves: i.curves, style: 'bright' });
    // Each stat is its value, then its icon.
    const stats: { value: string; stat: string }[] = [];
    let value = '';
    for (const s of fill(i.stats)) {
      if (s.kind === 'text') value = s.text.trim() || value;
      else if (s.kind === 'stat') stats.push({ value, stat: s.stat });
    }
    return { stats, desc: paragraphs(fill(i.desc)) };
  }

  /** A champion's role by name, and its unlock when it has one. */
  unit(id: string) {
    const u = this.units.get(id);
    if (!u) return null;
    return { role: u.role ? (this.data.roles[u.role] ?? null) : null, unlock: u.unlock };
  }
}

/** The catalog with each trait's breakpoints as the live patch has them, where the game text
 * has them; the catalog's own otherwise. */
export function withLiveBreakpoints(catalog: Catalog, text: GameText | null): Catalog {
  if (!text) return catalog;
  return {
    ...catalog,
    traits: catalog.traits.map((t) => {
      const live = text.breakpoints(t.id);
      return live ? { ...t, breakpoints: live } : t;
    }),
  };
}
