// The game's tooltip text (`planner_gamedata`, src-tauri/src/data/gamedata.rs; trimmed by
// crates/link/src/gamedata.rs): trait descriptions and tier effects, champion roles and unlock
// conditions, what items give and do, kept current with the live patch. The text is the game's own templates; `render`
// fills them in for the planner, where no game is running: every value as its tier sets it, and
// what depends on the live game (stack counters) left out.

import type { Catalog } from '../contract/types';

export type Curve = [number, number][];

export interface GameData {
  set: number;
  release: string | null;
  source: string;
  fetched_ms: number;
  roles: Record<string, string>;
  traits: TraitText[];
  units: UnitText[];
  items?: ItemText[];
}

export interface TraitText {
  id: string;
  name: string;
  desc: string;
  effects: TraitEffect[];
  /** Shown under the tiers. */
  post_desc?: string;
  curves: Record<string, Curve>;
  /** `<TFTAttribute>` values resolved without a game, one per star level. */
  attributes?: Record<string, number[]>;
}

export interface TraitEffect {
  min_units: number;
  max_units: number;
  style: number;
  desc: string;
  variables?: Record<string, number>;
}

export interface UnitText {
  id: string;
  role: string | null;
  unlock: { level: number | null; text: string } | null;
}

export interface ItemText {
  id: string;
  /** The line of stats it gives, a template. */
  stats?: string;
  /** What it does, one too. */
  desc?: string;
  curves?: Record<string, Curve>;
  /** `<TFTAttribute>` values known without a game: one that grows with the game's stages has each
   * stage's. */
  attributes?: Record<string, number[]>;
}

/** A run of tooltip text: plain, styled like the game's tags, a stat icon, or a line break. */
export type Span =
  | { kind: 'text'; text: string; style: SpanStyle | null }
  | { kind: 'stat'; stat: string }
  | { kind: 'br' };
export type SpanStyle = 'keyword' | 'bright' | 'stat' | 'rules' | 'reduced';

const STYLE_TAGS: Record<string, SpanStyle> = {
  keyword: 'keyword',
  bright: 'bright',
  colorstat: 'stat',
  colorradiant: 'bright',
  rules: 'rules',
  colorstatreduced: 'reduced',
  tftbonus: 'stat',
  scalelevel: 'stat',
  magicdamage: 'stat',
  colormagic: 'stat',
  physicaldamage: 'stat',
  truedamage: 'stat',
};

/** The game's stat icons, by the name after "icon." (or "Icon."), as short labels. */
export const STATS: Record<string, string> = {
  health: '♥',
  ad: 'AD',
  ap: 'AP',
  armor: 'Armor',
  mr: 'MR',
  as: 'AS',
  damageamp: 'Amp',
  critchance: 'Crit',
  critdmg: 'Crit Dmg',
  omnivamp: 'Omnivamp',
  dura: 'Durability',
  manaregen: 'Mana',
  mana: 'Mana',
  star: '★',
  '3star': '★★★',
  coin: 'Gold',
};

/** A curve read at a column: linear between its points, held flat past its ends. */
export function curveAt(curve: Curve | undefined, column: number): number | null {
  if (!curve?.length) return null;
  const pts = [...curve].sort((a, b) => a[0] - b[0]);
  if (column <= pts[0][0]) return pts[0][1];
  for (let i = 1; i < pts.length; i++) {
    const [x1, y1] = pts[i];
    if (column <= x1) {
      const [x0, y0] = pts[i - 1];
      return x1 === x0 ? y1 : y0 + ((y1 - y0) * (column - x0)) / (x1 - x0);
    }
  }
  return pts[pts.length - 1][1];
}

/** The game's value formats: a percent, a multiplier shown as the percent it adds (1.25 → 25%) or
 * takes away (0.9 → 10%). */
export type ValueFormat = 'plain' | 'percent' | 'minus1' | 'inverted';

function formatOf(format: string | undefined): ValueFormat {
  const f = format?.toLowerCase();
  if (f === 'p' || f === 'percent') return 'percent';
  if (f === 'minus1' || f === 'percentminusone') return 'minus1';
  if (f === 'invertedpercent') return 'inverted';
  return 'plain';
}

/** A value as the game prints it: at most two decimals (one for a percent), no trailing zeros. */
export function formatValue(v: number, format: ValueFormat): string {
  const percent = format !== 'plain';
  const share = format === 'minus1' ? v - 1 : format === 'inverted' ? 1 - v : v;
  const n = percent ? share * 100 : v;
  const rounded = Math.round(n * (percent ? 10 : 100)) / (percent ? 10 : 100);
  return `${Object.is(rounded, -0) ? 0 : rounded}${percent ? '%' : ''}`;
}

function attrs(tag: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const m of tag.matchAll(/(\w+)="([^"]*)"/g)) {
    const k = m[1].toLowerCase();
    if (!(k in out)) out[k] = m[2];
  }
  return out;
}

function statsOf(icon: string | undefined): string[] {
  if (!icon) return [];
  return icon
    .split(',')
    .map((s) =>
      s
        .trim()
        .toLowerCase()
        .replace(/^icon\./, '')
    )
    .filter((s) => s in STATS);
}

/**
 * A template without what only a running game can fill: `<TFTAttribute>` values (a progress
 * count like "(3/7)", a "Current:" line), string-table keys like
 * `{Set19.Unit.MissFortune.Tooltip.Dim1}` that the export leaves unresolved, and text shown only
 * for a live value (`<TFTConditionalStyle>` on an attribute; one on a tag stays, unwrapped). A run
 * of per-star values (`<TFTAttribute/>/<TFTAttribute/>/<TFTCurveTable format="p"/>`) keeps the
 * attributes the export resolved, in the last value's format.
 */
function withoutLiveValues(template: string, attributes: Record<string, number[]> = {}): string {
  return template
    .replace(/\{[A-Za-z0-9_.]+\}/g, '')
    .replace(
      /(<TFTConditionalStyle[^>]*>).*?<\/(TFTConditionalStyle)?>/gi,
      (block, open: string) => (/attributeId=|value=/i.test(open) ? '' : block)
    )
    .replace(/\s*\(<TFTAttribute[^>]*\/>\/[^)]*\)/g, '')
    .replace(
      /((?:<TFTAttribute[^>]*\/>\/)+)(<TFTCurveTable[^>]*\/>)/g,
      (_, run: string, last: string) => {
        const format = formatOf(attrs(last).format);
        const values = [...run.matchAll(/<TFTAttribute([^>]*)\/>/g)].map((m) => {
          const v = attributes[attrs(m[1]).attributeid ?? '']?.[0];
          return v === undefined ? null : formatValue(v, format);
        });
        return values.every((v) => v !== null) ? `${values.join('/')}/${last}` : last;
      }
    )
    .split(/\r\n|\r|\n/)
    .filter((line) => !/<TFTAttribute/i.test(line))
    .map((line) => line.trimStart())
    .join('\n');
}

/**
 * An item's template with its `<TFTAttribute>` values written in: one that grows with the stage as
 * its range. What only a running game knows goes: a counter's line ("Current Hats: 3"), an aside in
 * brackets; anywhere else it is "some".
 */
function withItemValues(template: string, attributes: Record<string, number[]> = {}): string {
  const tag = /<TFTAttribute([^>]*)\/>/gi;
  const valuesOf = (rest: string) => attributes[attrs(rest).attributeid ?? ''] ?? [];
  const live = (text: string) => [...text.matchAll(tag)].some((m) => !valuesOf(m[1]).length);
  const counts = (line: string) =>
    live(line) && /:\s*$/.test(line.replace(/<TFTAttribute.*/i, '').replace(/<[^>]*>/g, ''));
  return template
    .split(/\r\n|\r|\n/)
    .filter((line) => !counts(line))
    .join('\n')
    .replace(/\s*\([^()]*\)/g, (aside) => (live(aside) ? '' : aside))
    .replace(tag, (_, rest: string) => {
      const { format, icon } = attrs(rest);
      const values = valuesOf(rest).map((v) => formatValue(v, formatOf(format)));
      if (!values.length) return 'some';
      const range = [...new Set([values[0], values[values.length - 1]])].join('–');
      return `<Bright>${range}</>${icon ? `<img id="${icon}"/>` : ''}`;
    });
}

/**
 * Fills in one template. `curves` and `column` serve `<TFTCurveTable>`, `variables` Community
 * Dragon's `@Name@` and `@Name*100@`. Tags the planner can't fill (live counters, inline trait
 * images) are left out; an unknown tag keeps its text. A value stands out as its own tag says, or
 * as `values` does in text without a style.
 */
export function render(
  template: string,
  ctx: {
    curves?: Record<string, Curve>;
    variables?: Record<string, number>;
    attributes?: Record<string, number[]>;
    column?: number;
    values?: SpanStyle;
  } = {}
): Span[] {
  const out: Span[] = [];
  const styles: (SpanStyle | null)[] = [];
  let hidden = 0;
  const around = () => [...styles].reverse().find((s) => s) ?? null;
  const text = (t: string, style = around()) => {
    if (hidden || !t) return;
    const last = out[out.length - 1];
    if (last?.kind === 'text' && last.style === style) last.text += t;
    else out.push({ kind: 'text', text: t, style });
  };
  const plain = (t: string) => {
    const parts = t.replace(/\r\n?/g, '\n').split('\n');
    parts.forEach((p, i) => {
      if (i && !hidden) out.push({ kind: 'br' });
      text(
        p.replace(/@([A-Za-z0-9_.]+)(?:\*(\d+(?:\.\d+)?))?@/g, (_, name: string, mul?: string) => {
          const v = ctx.variables?.[name];
          return v === undefined ? '?' : formatValue(v * (mul ? Number(mul) : 1), 'plain');
        })
      );
    });
  };

  template = withoutLiveValues(template, ctx.attributes);
  const re = /<(\/?)([A-Za-z]*)([^>]*?)(\/?)>/g;
  let at = 0;
  for (const m of template.matchAll(re)) {
    plain(template.slice(at, m.index));
    at = m.index! + m[0].length;
    const [, closing, rawName, rest, selfClosing] = m;
    const name = rawName.toLowerCase();
    if (closing) {
      if (hidden) hidden--;
      else styles.pop();
      continue;
    }
    if (name === 'br') {
      if (!hidden) out.push({ kind: 'br' });
      continue;
    }
    if (name === 'tftcurvetable') {
      const a = attrs(rest);
      const v = curveAt(ctx.curves?.[a.row ?? ''], Number(a.column ?? ctx.column ?? 1));
      const shown = v === null ? '?' : formatValue(v, formatOf(a.format));
      const style = STYLE_TAGS[a.style?.toLowerCase()] ?? around() ?? ctx.values ?? null;
      text(v !== null && a.parens === 'true' ? `(${shown})` : shown, style);
      if (!hidden) for (const stat of statsOf(a.icon)) out.push({ kind: 'stat', stat });
      continue;
    }
    if (name === 'img') {
      if (!hidden) for (const stat of statsOf(attrs(rest).id)) out.push({ kind: 'stat', stat });
      continue;
    }
    if (name === 'tftattribute') continue;
    if (selfClosing) continue;
    if (name === 'tftconditionalstyle' && /attributeId=|value=/i.test(rest)) {
      // Shown only for a live value; the planner has none.
      hidden++;
      continue;
    }
    if (hidden) {
      // A tag opened inside hidden text closes with `</>` too.
      hidden++;
      continue;
    }
    styles.push(STYLE_TAGS[name] ?? null);
  }
  plain(template.slice(at));
  // No break to lead or trail, and never two in a row.
  const tidy = out.filter((s, i) => s.kind !== 'br' || (i > 0 && out[i - 1].kind !== 'br'));
  while (tidy[tidy.length - 1]?.kind === 'br') tidy.pop();
  // Nothing but blanks left (every line needed a live value): no text at all.
  return tidy.some((s) => s.kind === 'stat' || (s.kind === 'text' && s.text.trim())) ? tidy : [];
}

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

/** A trait's tooltip, values filled in. */
export interface TraitTip {
  desc: Span[];
  effects: TierTip[];
  /** Text under the tiers. */
  post: Span[];
}

export interface TierTip {
  min: number;
  style: number;
  text: Span[];
  /**
   * One of several effects at the same count whose higher style needs more than the count
   * (a prismatic version, or the record side not picked): never lit from the count alone.
   */
  conditional: boolean;
}

/** A champion's tooltip: the role's name and the unlock, when it has one. */
export interface UnitTip {
  role: string | null;
  unlock: { level: number | null; text: string } | null;
}

/** An item's tooltip, values filled in. */
export interface ItemTip {
  stats: { value: string; stat: string }[];
  /** What it does, a paragraph each. */
  desc: Span[][];
}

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
  private items = new Map<string, ItemText>();
  private itemTips = new Map<string, ItemTip>();
  private traits = new Map<string, TraitText>();
  private units = new Map<string, UnitText>();
  private traitTips = new Map<string, TraitTip>();
  /** The champions the game keeps locked until a condition is met, by id. */
  readonly unlockable: ReadonlySet<string>;

  constructor(readonly data: GameData) {
    for (const t of data.traits) this.traits.set(t.id, t);
    for (const u of data.units) this.units.set(u.id, u);
    for (const i of data.items ?? []) this.items.set(i.id, i);
    this.unlockable = new Set(data.units.filter((u) => u.unlock).map((u) => u.id));
  }

  trait(id: string): TraitTip | null {
    const cached = this.traitTips.get(id);
    if (cached) return cached;
    const t = this.traits.get(id);
    if (!t) return null;
    const ctx = { curves: t.curves, attributes: t.attributes };
    const tiers = tiersOf(t);
    const mins = tierCounts(t);
    const tip: TraitTip = {
      desc: render(t.desc, ctx),
      effects: tiers.map((e) => ({
        min: e.min_units,
        style: e.style,
        // A tier's values sit in its column, the tier's rank, unless the template names one.
        text: render(e.desc, {
          ...ctx,
          variables: e.variables,
          column: mins.indexOf(e.min_units) + 1,
        }),
        conditional: tiers.some((o) => o.min_units === e.min_units && o.style < e.style),
      })),
      post: render(t.post_desc ?? '', ctx),
    };
    this.traitTips.set(id, tip);
    return tip;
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

  item(id: string): ItemTip | null {
    const cached = this.itemTips.get(id);
    if (cached) return cached;
    const i = this.items.get(id);
    if (!i) return null;
    const fill = (template = '') =>
      render(withItemValues(template, i.attributes), { curves: i.curves, values: 'bright' });
    const tip: ItemTip = { stats: [], desc: paragraphs(fill(i.desc)) };
    // Each stat is its value, then its icon.
    let value = '';
    for (const s of fill(i.stats)) {
      if (s.kind === 'text') value = s.text.trim() || value;
      else if (s.kind === 'stat') tip.stats.push({ value, stat: s.stat });
    }
    this.itemTips.set(id, tip);
    return tip;
  }

  unit(id: string): UnitTip | null {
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
