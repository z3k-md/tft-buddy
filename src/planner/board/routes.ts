// The ways from a board to Smeech's unlock (docs/planner.md): fight one round at level 9 with nine
// traits active, a champion's own not counted. A route says whom to buy, who comes off the bench
// and who sits that round out. The search is exact: no shown route could do with fewer buys, or
// with as many buys and fewer of the board's champions sitting out.
import type { CatalogIndex } from '../catalog';
import { adds, type Stars } from '../rules/tally';
import { SHOP_ODDS, type CatalogUnit } from '../../contract';

export const SMEECH = 'DA_Smeech19';
/** The traits his unlock takes. */
export const TRAITS_NEEDED = 9;
/** The team at level 9, before anything that adds to it. */
export const TEAM_SLOTS = 9;
/** More than augments and items give in any game. */
export const MOST_SLOTS = 12;

/** Routes longer than this aren't looked for. */
const MAX_BUYS = 4;
const MAX_ROUTES = 3;
/** How many others a route names for one of its buys. */
const MAX_OTHERS = 2;
/** The shop's chance of each cost at level 8, where most of the buying is done, percent. */
const ODDS: readonly number[] = SHOP_ODDS[8 - 1];

export interface RouteAsk {
  /** The board's champions, copies too: one counts for nothing but takes a place. */
  board: readonly string[];
  /** The champions the player has, on the board or not. */
  held: Stars;
  /** One for each emblem, by its trait. */
  bonus: readonly string[];
  /** Champions on the board that stay on it. */
  pinned: ReadonlySet<string>;
  slots: number;
}

export interface Route {
  /** Whom to buy, and for each who would do as well. */
  buys: { id: string; or: string[] }[];
  /** Who comes off the bench. */
  bench: string[];
  /** Who leaves the board for the round. */
  sits: string[];
  /** Everyone who fights it. */
  team: string[];
  /** The traits it adds to the board's, and those it gives up. */
  gains: string[];
  losses: string[];
}

/** A champion as the search counts it. */
interface Piece {
  id: string;
  /** The shared traits it has, by number. */
  traits: number[];
  /** What it adds to each. */
  adds: number[];
  slots: number;
}

/** The trait counts of a team, kept up as pieces come and go. */
class Tally {
  active = 0;
  private counts: Uint8Array;
  /** How many inactive traits are short by each number. */
  private short = new Uint8Array(32);

  constructor(private first: readonly number[]) {
    this.counts = new Uint8Array(first.length);
    for (const n of first) this.short[n]++;
  }

  add(p: Piece) {
    for (let i = 0; i < p.traits.length; i++) this.step(p.traits[i], p.adds[i]);
  }

  take(p: Piece) {
    for (let i = 0; i < p.traits.length; i++) this.step(p.traits[i], -p.adds[i]);
  }

  step(trait: number, by: number) {
    const missing = this.first[trait] - this.counts[trait];
    this.counts[trait] += by;
    if (missing > 0) this.short[missing]--;
    else this.active--;
    if (missing - by > 0) this.short[missing - by]++;
    else this.active++;
  }

  /** How many traits a bought champion would complete. */
  completes(p: Piece): number {
    let n = 0;
    for (const t of p.traits) if (this.first[t] - this.counts[t] === 1) n++;
    return n;
  }

  /** Whether `buys` more champions could get to `traits`, each adding one to `most` at best. */
  canReach(traits: number, buys: number, most: number): boolean {
    let need = traits - this.active;
    let steps = buys * most;
    for (let missing = 1; need > 0 && missing <= buys; missing++) {
      const n = Math.min(this.short[missing], Math.floor(steps / missing));
      need -= n;
      steps -= n * missing;
    }
    return need <= 0;
  }

  isActive(trait: number): boolean {
    return this.counts[trait] >= this.first[trait];
  }
}

/** A way that works, before it's put in words. */
interface Found {
  /** Those of the board and the bench who fight. */
  kept: Piece[];
  bought: Piece[];
  /** How hard the buys are to find, then how much gold sits out: less is better. */
  rank: [number, number];
}

/** Calls `use` with each way to pick `n` of `from`. The array is reused. */
function choose(from: readonly Piece[], n: number, use: (picked: readonly Piece[]) => void) {
  const picked: Piece[] = [];
  const go = (at: number) => {
    if (picked.length === n) return use(picked);
    for (let i = at; i <= from.length - (n - picked.length); i++) {
      picked.push(from[i]);
      go(i + 1);
      picked.pop();
    }
  };
  go(0);
}

/** The best routes first, each by other champions than those before it as far as can be; none when
 * it takes more than MAX_BUYS. */
export function findRoutes(index: CatalogIndex, ask: RouteAsk): Route[] {
  const shared = index.traits.filter((t) => t.kind !== 'unique' && t.breakpoints.length);
  const numbers = new Map(shared.map((t, i) => [t.id, i]));
  const piece = (u: CatalogUnit): Piece => {
    const traits = u.traits.filter((t) => numbers.has(t));
    return {
      id: u.id,
      traits: traits.map((t) => numbers.get(t)!),
      adds: traits.map((t) => adds(u.id, t, ask.held)),
      slots: u.slots,
    };
  };
  const pieces = (ids: Iterable<string>) =>
    [...new Set(ids)].flatMap((id) => {
      const unit = index.unit(id);
      return unit && id !== SMEECH ? [piece(unit)] : [];
    });
  const tallyOf = (team: readonly Piece[]) => {
    const tally = new Tally(shared.map((t) => t.breakpoints[0]));
    for (const id of ask.bonus) if (numbers.has(id)) tally.step(numbers.get(id)!, 1);
    for (const p of team) tally.add(p);
    return tally;
  };

  const once = pieces(ask.board);
  const onBoard = new Set(once.map((p) => p.id));
  const copies = [...onBoard].flatMap((id) => {
    const more = ask.board.filter((u) => u === id).length - 1;
    const { slots } = index.unit(id)!;
    return Array.from({ length: more }, (): Piece => ({ id, traits: [], adds: [], slots }));
  });
  const board = [...once, ...copies];
  const cost = (p: Piece) => index.unit(p.id)!.cost;
  /** Whether joining the board could help. Each who joins takes one slot, which the search counts on:
   * Baron Nashor, who takes two, has no shared trait. */
  const joins = (p: Piece) => p.traits.length > 0 && p.slots === 1 && !onBoard.has(p.id);
  const bench = pieces(ask.held.keys()).filter(joins);
  const pool = pieces(index.units.map((u) => u.id)).filter(
    (p) => joins(p) && !ask.held.has(p.id) && !index.unlockable.has(p.id) && cost(p) <= ODDS.length
  );
  const most = Math.max(0, ...pool.map((p) => p.traits.length));
  const benchable = board.filter((p) => !ask.pinned.has(p.id));
  const before = tallyOf(board);

  // Those the player has are in the shop like any other.
  const rivals = new Map<number, number>();
  for (const u of index.units)
    if (!index.unlockable.has(u.id) || ask.held.has(u.id))
      rivals.set(u.cost, (rivals.get(u.cost) ?? 0) + 1);
  /** The shop slots it takes to see one, on average. */
  const wait = (p: Piece) => (100 * rivals.get(cost(p))!) / ODDS[cost(p) - 1];
  const gold = (p: Piece) =>
    cost(p) * (copies.includes(p) ? 1 : 3 ** ((ask.held.get(p.id) ?? 1) - 1));
  const sum = (of: readonly Piece[], by: (p: Piece) => number) => of.reduce((n, p) => n + by(p), 0);

  /** Every way with this many buys and this many of the board sitting out. */
  function search(buys: number, sitting: number): Found[] {
    const found: Found[] = [];
    const bought: Piece[] = [];
    const tally = tallyOf(board);

    choose(benchable, sitting, (sits) => {
      const stay = board.filter((p) => !sits.includes(p));
      const free = ask.slots - buys - sum(stay, (p) => p.slots);
      if (free < 0) return;
      const rank = sum(sits, gold);
      const keep = (joined: readonly Piece[]) =>
        found.push({
          kept: [...stay, ...joined],
          bought: [...bought],
          rank: [sum(bought, wait), rank],
        });
      const buy = (from: number, left: number, joined: readonly Piece[]) => {
        if (left === 0) {
          if (tally.active >= TRAITS_NEEDED) keep(joined);
          return;
        }
        if (!tally.canReach(TRAITS_NEEDED, left, most)) return;
        for (let i = from; i <= pool.length - left; i++) {
          const p = pool[i];
          if (left === 1 && tally.active + tally.completes(p) < TRAITS_NEEDED) continue;
          bought.push(p);
          tally.add(p);
          buy(i + 1, left - 1, joined);
          tally.take(p);
          bought.pop();
        }
      };
      for (const p of sits) tally.take(p);
      choose(bench, Math.min(free, bench.length), (joined) => {
        for (const p of joined) tally.add(p);
        buy(0, buys, joined);
        for (const p of joined) tally.take(p);
      });
      for (const p of sits) tally.add(p);
    });
    return found.sort((a, b) => a.rank[0] - b.rank[0] || a.rank[1] - b.rank[1]);
  }

  /** The same way without the bench's champions it can do without. */
  function trimmed({ kept, bought }: Found): Piece[] {
    let team = [...kept, ...bought];
    for (const p of kept) {
      const without = team.filter((o) => o !== p);
      if (!board.includes(p) && tallyOf(without).active >= TRAITS_NEEDED) team = without;
    }
    return team;
  }

  /** For the one buy that has the most who'd do as well in this team, who they are. */
  function others(team: readonly Piece[], bought: readonly Piece[]): Map<string, string[]> {
    const instead = bought.map((p) => {
      const rest = tallyOf(team.filter((o) => o !== p));
      const does = (o: Piece) => rest.active + rest.completes(o) >= TRAITS_NEEDED;
      return pool.filter((o) => !bought.includes(o) && does(o)).sort((a, b) => wait(a) - wait(b));
    });
    const best = Math.max(0, ...instead.map((o) => o.length));
    const at = instead.findIndex((o) => o.length === best);
    return new Map(at < 0 ? [] : [[bought[at].id, instead[at].map((p) => p.id)]]);
  }

  function worded(way: Found): Route {
    const team = trimmed(way);
    const after = tallyOf(team);
    const or = others(team, way.bought);
    const which = (test: (trait: number) => boolean) =>
      shared.filter((_, i) => test(i)).map((t) => t.id);
    return {
      buys: way.bought.map((p) => ({ id: p.id, or: (or.get(p.id) ?? []).slice(0, MAX_OTHERS) })),
      bench: bench.filter((p) => team.includes(p)).map((p) => p.id),
      sits: board.filter((p) => !team.includes(p)).map((p) => p.id),
      team: team.map((p) => p.id),
      gains: which((t) => after.isActive(t) && !before.isActive(t)),
      losses: which((t) => !after.isActive(t) && before.isActive(t)),
    };
  }

  /** The best way, then each time the best of those that share the fewest buys with the ones
   * already in. */
  function pick(ways: readonly Found[]): Route[] {
    const named = new Set<string>();
    const routes: Route[] = [];
    while (routes.length < MAX_ROUTES) {
      let next: Found | null = null;
      let fewest = routes.length ? ways[0].bought.length : Infinity;
      for (const way of ways) {
        const again = way.bought.filter((p) => named.has(p.id)).length;
        if (again < fewest) [next, fewest] = [way, again];
      }
      if (!next) break;
      const route = worded(next);
      for (const { id, or } of route.buys) for (const n of [id, ...or]) named.add(n);
      routes.push(route);
    }
    return routes;
  }

  for (let buys = 0; buys <= MAX_BUYS; buys++) {
    for (let sitting = 0; sitting <= benchable.length; sitting++) {
      const ways = search(buys, sitting);
      if (ways.length) return pick(ways);
    }
  }
  return [];
}
