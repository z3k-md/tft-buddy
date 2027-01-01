// How the Collab badge and its card read their numbers.
import { shadeOf } from '../ui/colours';

/** The share that came first or second. */
export const top2 = (places: readonly number[]) => places[0] + places[1];

/** How far apart two shares are for each shade, of firsts as of top 2s. */
const SHADE = 0.08;
/** A share's colour class against the other boards' `par`. */
export const versus = (share: number, par: number) => shadeOf((share - par) / SHADE);
