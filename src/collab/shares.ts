// How the Collab badge and its card read their numbers.
import { shadeOf } from '../planner/stats';

/** The share that came first or second. */
export const top2 = (places: readonly number[]) => places[0] + places[1];

/** A share's colour class against the other boards' `par`. */
export const versus = (share: number, par: number) => shadeOf((share - par) / 0.08);
