// The markup of the game's tooltip templates. `render` fills one in for the planner, where no game
// is running: every value as its tier sets it, and what depends on the live game (stack counters)
// left out.

export type Curve = [number, number][];

/** A run of tooltip text: plain, styled like the game's tags, a stat icon, or a line break. */
export type Span =
  | { kind: 'text'; text: string; style: SpanStyle | null }
  | { kind: 'stat'; stat: string }
  | { kind: 'br' };
export type SpanStyle = 'keyword' | 'bright' | 'stat' | 'rules' | 'reduced';

/** What the game's tags say of the text in them. */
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

const LINE_BREAK = /\r\n|\r|\n/;
/** Community Dragon's `@Name@` and `@Name*100@`. */
const VARIABLE = /@([A-Za-z0-9_.]+)(?:\*(\d+(?:\.\d+)?))?@/g;
/** What marks a `<TFTConditionalStyle>` whose text shows only for a live value; one on a tag stays. */
const LIVE_ONLY = /attributeId=|value=/i;

/**
 * A template without what the export leaves open: string-table keys like
 * `{Set19.Unit.MissFortune.Tooltip.Dim1}` and progress counts ("(3/7)"). A run of per-star values
 * (`<TFTAttribute/>/<TFTAttribute/>/<TFTCurveTable format="p"/>`) keeps the attributes the export
 * resolved, in the last value's format.
 */
function tidied(template: string, attributes: Record<string, number[]> = {}): string {
  return template
    .replace(/\{[A-Za-z0-9_.]+\}/g, '')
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
    );
}

/**
 * An item's template with its `<TFTAttribute>` values written in: one that grows with the stage as
 * its range. What only a running game knows goes: a counter's line ("Current Hats: 3"), an aside in
 * brackets; anywhere else it is "some".
 */
export function withItemValues(
  template: string,
  attributes: Record<string, number[]> = {}
): string {
  const tag = /<TFTAttribute([^>]*)\/>/gi;
  const valuesOf = (rest: string) => attributes[attrs(rest).attributeid ?? ''] ?? [];
  const live = (text: string) => [...text.matchAll(tag)].some((m) => !valuesOf(m[1]).length);
  const counts = (line: string) =>
    live(line) && /:\s*$/.test(line.replace(/<TFTAttribute.*/i, '').replace(/<[^>]*>/g, ''));
  return template
    .split(LINE_BREAK)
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

/** What a template's tags take their values from. */
interface Values {
  /** For `<TFTCurveTable>`, by row. */
  curves?: Record<string, Curve>;
  /** Where to read a curve whose tag doesn't say. */
  column?: number;
  /** For `@Name@`. */
  variables?: Record<string, number>;
  /** For `<TFTAttribute>`: what the export resolved. */
  attributes?: Record<string, number[]>;
  /** How a value stands out where neither its tag nor the text around it says. */
  style?: SpanStyle;
}

/**
 * Fills in one template. What the planner can't fill goes: inline trait images, text shown only for
 * a live value, and the whole line of a live counter ("Current: 3"). An unknown tag keeps its text.
 */
export function render(template: string, values: Values = {}): Span[] {
  const out: Span[] = [];
  /** What each open tag does to the text in it. */
  const open: (SpanStyle | 'hidden' | null)[] = [];
  const around = () => open.findLast((s): s is SpanStyle => s !== null && s !== 'hidden') ?? null;
  const hidden = () => open.includes('hidden');
  /** Where the line being read starts, and whether it has a live counter. */
  let start = 0;
  let live = false;

  function endLine() {
    if (live) out.length = start;
    live = false;
  }
  function breakLine() {
    if (hidden()) return;
    endLine();
    put({ kind: 'br' });
    start = out.length;
  }
  function put(span: Span) {
    if (hidden()) return;
    const last = out.at(-1);
    if (span.kind === 'text' && last?.kind === 'text' && last.style === span.style)
      last.text += span.text;
    else out.push(span);
  }
  function putText(text: string, style = around()) {
    const shown = out.length === start ? text.trimStart() : text;
    if (shown) put({ kind: 'text', text: shown, style });
  }
  function putStats(icon: string | undefined) {
    for (const stat of statsOf(icon)) put({ kind: 'stat', stat });
  }
  function putCurve(tag: Record<string, string>) {
    const value = curveAt(values.curves?.[tag.row ?? ''], Number(tag.column ?? values.column ?? 1));
    const shown = value === null ? '?' : formatValue(value, formatOf(tag.format));
    putText(
      value !== null && tag.parens === 'true' ? `(${shown})` : shown,
      STYLE_TAGS[tag.style?.toLowerCase()] ?? around() ?? values.style ?? null
    );
    putStats(tag.icon);
  }
  /** What's between two tags. */
  function putPlain(text: string) {
    text.split(LINE_BREAK).forEach((line, i) => {
      if (i) breakLine();
      putText(line.replace(VARIABLE, (_, name: string, times = '1') => variable(name, times)));
    });
  }
  function variable(name: string, times: string) {
    const value = values.variables?.[name];
    return value === undefined ? '?' : formatValue(value * Number(times), 'plain');
  }

  const text = tidied(template, values.attributes);
  let at = 0;
  for (const m of text.matchAll(/<(\/?)([A-Za-z]*)([^>]*?)(\/?)>/g)) {
    putPlain(text.slice(at, m.index));
    at = m.index + m[0].length;
    const [, closes, name, rest, selfCloses] = m;
    const tag = name.toLowerCase();
    if (closes) open.pop();
    else if (tag === 'br') breakLine();
    else if (tag === 'tftcurvetable') putCurve(attrs(rest));
    else if (tag === 'img') putStats(attrs(rest).id);
    else if (tag === 'tftattribute') live ||= !hidden();
    else if (selfCloses) continue;
    else if (tag === 'tftconditionalstyle' && LIVE_ONLY.test(rest)) open.push('hidden');
    else open.push(STYLE_TAGS[tag] ?? null);
  }
  putPlain(text.slice(at));
  endLine();

  // No break to lead or trail, and never two in a row.
  const tidy = out.filter((s, i) => s.kind !== 'br' || (i > 0 && out[i - 1].kind !== 'br'));
  if (tidy.at(-1)?.kind === 'br') tidy.pop();
  // Nothing but blanks left (every line needed a live value): no text at all.
  return tidy.some((s) => s.kind === 'stat' || (s.kind === 'text' && s.text.trim())) ? tidy : [];
}
