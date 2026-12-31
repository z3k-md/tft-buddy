// How good a comp's numbers are beside an average player's.
import type { InjectionKey, Ref } from 'vue';
import type { SampleAverage } from '../contract';
import { type Shade, shadeOf } from '../ui/colours';

/** What an average player gets, and how far off it one shade is. */
const PAR = {
  avg_place: { par: 4.5, shade: -0.1 },
  top4_rate: { par: 0.5, shade: 0.02 },
  win_rate: { par: 0.125, shade: 0.015 },
};

/** What the averages in the planner are held against: how all of the boards counted placed. */
export const AVERAGE: InjectionKey<Readonly<Ref<Partial<SampleAverage> | null>>> =
  Symbol('average');

/** A colour class for one of a comp's numbers, from red through yellow (an average player's, or
 * `average`'s) to green. */
export function grade(
  by: keyof typeof PAR,
  value: number,
  average: Partial<SampleAverage> | null = null
): Shade {
  const { par, shade } = PAR[by];
  return shadeOf((value - (average?.[by] ?? par)) / shade);
}
