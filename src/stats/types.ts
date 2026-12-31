// What the game-state reader sends the stats window (src-tauri/src/windows/stats_window.rs,
// crates/gamestate/src/state.rs).

export const STATE_EVENT = 'gamestate://state';

/** How a field looked in the newest cut: showing its value; showing another that waits for a
 * second read; there but unreadable; or off screen or covered. */
export type Sight = 'seen' | 'doubted' | 'unreadable' | 'hidden';

/** A field as the reader knows it: its last trusted value (null until there is one), held while
 * it's out of sight. Times are capture times, Unix ms, 0 without a value. */
export interface Known<T> {
  value: T | null;
  confirmed_ms: number;
  changed_ms: number;
  sight: Sight;
  /** The newest read's text; empty when there was none. */
  raw: string;
  /** A value read once that doesn't follow from the trusted one. */
  doubt: { value: T; t_ms: number } | null;
}

export interface Player {
  slot: number;
  /** Empty for the local player, null when the name is covered or unreadable. */
  name: string | null;
  hp: number | null;
  you: boolean;
  /** Which of the other players this is, the same for the whole match; null for the local player
   * and when it can't be told. */
  id: number | null;
}

/** The loading screen a match began with. */
export interface Loading {
  since_ms: number;
  seen_ms: number;
  cards: { name: string | null; you: boolean }[];
}

/** A rectangle in frame pixels. */
export interface Px {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** One of the player's units, found by its health bar. */
export interface BoardUnit {
  place: 'board' | 'bench';
  /** "A1" (the row nearest the middle, its leftmost hex) to "D7", or "bench1" to "bench9". */
  spot: string;
  /** 1 to 3; null when the bar's emblem couldn't be read. */
  star: number | null;
  /** Which champion it is, by set pack id; null when that isn't sure. */
  unit_id: string | null;
  bar: Px;
  body: Px;
}

/** The player's units as last seen on a planning board. */
export interface BoardRead {
  t_ms: number;
  enemies: boolean;
  /** A tooltip lies over part of it: units under it aren't among these. */
  covered: boolean;
  units: BoardUnit[];
}

/** A row of the trait list. */
export interface TraitRow {
  /** Null when it couldn't be read. */
  name: string | null;
  /** How many different champions with it are on the board, emblems counted; K/DA's stars. */
  count: number;
  active: boolean;
}

export interface TraitsRead {
  rows: TraitRow[];
  /** How many traits there are besides the rows shown. */
  more: number | null;
}

/** One of the player's augments. */
export interface Augment {
  /** Riot's id: several when they share the icon and it isn't known which it is, none when the
   * icon isn't known. */
  ids: string[];
  name: string | null;
  tier: 'silver' | 'gold' | 'prismatic' | null;
  /** The round it first showed in; null when it was there before the reader was. */
  since: { stage: number; round: number } | null;
}

/** What a frame shows (crates/gamestate/src/gate.rs). */
export type Scene = 'off' | 'dimmed' | 'unsure' | 'carousel' | 'fight' | 'away' | 'home';

/** What is known of every field. */
export interface GameState {
  /** What the newest frame showed. The board is read only at home. */
  scene: Scene;
  stage: Known<{ stage: number; round: number }>;
  timer: Known<number>;
  level: Known<number>;
  xp: Known<{ current: number; needed: number }>;
  /** The shop odds by cost, percent, by the trusted level. */
  odds: number[] | null;
  gold: Known<number>;
  streak: Known<number>;
  shop: Known<{ name: string | null }[]>;
  /** A row for each place, first at the top. */
  players: Known<Player>[];
  loading: Loading | null;
  board: Known<BoardRead>;
  /** Held whole: a list with a row covered doesn't replace it. */
  traits: Known<TraitsRead>;
  /** In the order they came. */
  augments: Known<Augment[]>;
}

/** The app's own cost, its WebView2 processes included (src-tauri/src/dev/usage.rs). */
export interface Usage {
  /** Percent of the whole machine's CPU since the sample before; null for the first. */
  cpu: number | null;
  /** Private working set, bytes. */
  memory: number;
}

export interface StatePayload {
  state: GameState;
  /** What the app itself uses; null until it's sampled. */
  usage: Usage | null;
  /** When this was sent, Unix ms. */
  now_ms: number;
  /** The window is down to its header. */
  collapsed: boolean;
}
