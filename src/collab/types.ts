// What Rust sends of the Collab badge (src-tauri/src/collab_badge.rs).

/** The badge, or null while the match's Collab group isn't known: to its own window. */
export const BADGE_EVENT = 'collab://badge';
/** The card to draw over the game, or null: to the overlay. */
export const CARD_EVENT = 'collab://card';

export interface CollabBadge {
  trait_id: string;
  /** Everyone with Collab this match, the cheapest first. */
  units: { unit_id: string; name: string; cost: number }[];
  /** How boards that ran the group placed, by breakpoint; empty without stats. */
  steps: { at: number; average: number; boards: number }[];
}

/** The card, and where its badge is as shares of the window. */
export interface CollabCard {
  badge: CollabBadge;
  x: number;
  y: number;
  w: number;
  h: number;
}
