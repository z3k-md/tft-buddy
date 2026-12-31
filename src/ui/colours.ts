// What the colours of styles.css stand for.

/** The CSS colour variable for a unit cost. */
export function costVar(cost: number): string {
  return `var(--cost-${[1, 2, 3, 4, 5, 7].includes(cost) ? cost : 1})`;
}

/** A trait style's colour, as a value for `--c`; none for an inactive trait. */
export function styleVar(style: number): string | undefined {
  return style ? `var(--trait-${style})` : undefined;
}

/** A delta's colour class; one that reads ±0.00 is neither. */
export const tone = (d: number | null) =>
  d === null || Math.abs(d) < 0.005 ? '' : d < 0 ? 'good' : 'bad';

/** From red through yellow to green. */
const SHADES = ['worst', 'worse', 'par', 'better', 'best'] as const;
export type Shade = (typeof SHADES)[number];

/** The colour class for a number `off` shades from an average one, better above 0. */
export const shadeOf = (off: number): Shade =>
  SHADES[[-2, -0.5, 0.5, 2].filter((step) => off >= step).length];
