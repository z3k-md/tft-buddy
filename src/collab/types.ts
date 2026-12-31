// What Rust sends of the Collab badge (src-tauri/src/windows/collab_badge.rs), and how its numbers read.
import { shadeOf } from '../planner/stats';

/** The badge, or null while the match's Collab group isn't known: to its own window. */
export const BADGE_EVENT = 'collab://badge';
/** The card to draw over the game, or null: to the overlay. */
export const CARD_EVENT = 'collab://card';

export interface BadgeUnit {
  unit_id: string;
  name: string;
  cost: number;
  /** In the match's group; Sona, who has Collab every match, isn't. */
  grouped: boolean;
}

export interface CollabBadge {
  trait_id: string;
  /** Everyone with Collab this match, the cheapest first. */
  units: BadgeUnit[];
  /** The share of boards that ended at level 9 or above in each place, 1st to 8th: with Collab on or
   * Sona, and the others in the same games. Null without stats. */
  late: { collab: number[]; others: number[] } | null;
  /** The boards to end on with Sona, the best for the group first. */
  finishes: { units: BadgeUnit[]; top2: number }[];
}

/** The card, and where its badge is as shares of the window. */
export interface CollabCard {
  badge: CollabBadge;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The share that came first or second. */
export const top2 = (places: readonly number[]) => places[0] + places[1];

/** A share's colour class against the other boards' `par`. */
export const versus = (share: number, par: number) => shadeOf((share - par) / 0.08);
