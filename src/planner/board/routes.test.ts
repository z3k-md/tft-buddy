// `bun test`. The routes to Smeech, over the frozen Set 19 set pack.
import { describe, expect, test } from 'bun:test';
import gamedata from '../../../crates/planner/tests/fixtures/gamedata.set19.json';
import pack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from '../catalog';
import { GameText } from '../tips/gamedata';
import type { GameData } from '../../contract';
import { findRoutes, SMEECH, TRAITS_NEEDED, type RouteAsk } from './routes';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import { activeTraits, tallyTraits, type Stars } from '../tally';

const { unlockable } = new GameText(gamedata as unknown as GameData);
const index = new CatalogIndex(catalogFromSetpack(pack as SetPackJson), unlockable);

const id = (name: string) => index.units.find((u) => u.name === name)!.id;
const ids = (names: string) => names.split(', ').map(id);
const names = (of: readonly string[]) => of.map((u) => index.nameOf(u)).sort();

/** A board and a bench by name, everyone at one star but for `stars`. */
function ask(board: string, bench = '', more: Partial<RouteAsk> = {}): RouteAsk {
  const all = [...ids(board), ...(bench ? ids(bench) : [])];
  return {
    board: ids(board),
    held: new Map(all.map((u) => [u, 1])),
    bonus: [],
    pinned: new Set(),
    slots: 9,
    ...more,
  };
}
const active = (team: readonly string[], stars?: Stars) =>
  activeTraits(
    tallyTraits(
      index,
      team.map((unit_id) => ({ unit_id, hex: null })),
      [],
      undefined,
      stars
    )
  );

const AHRI = "K'Sante, Galio, Garen, Leona, Ahri, Nidalee, Nunu & Willump, Dr. Mundo";
const SPARK = 'Briar, Elise, Shyvana, Annie, Aurora, Lux, Mel, Swain';

describe('findRoutes', () => {
  test('one way with the fewest buys is the only route', () => {
    const routes = findRoutes(index, ask(AHRI, 'Lucian, Kayn, Mel'));
    expect(routes).toHaveLength(1);
    const [route] = routes;
    expect(names(route.buys.map((b) => b.id))).toEqual(['Neeko', 'Swain']);
    expect(names(route.bench)).toEqual(['Lucian', 'Mel']);
    expect(route.sits).toHaveLength(3);
    expect(route.team).toHaveLength(9);
    expect(active(route.team)).toBe(TRAITS_NEEDED);
  });

  test('ways that tie come as different routes, each with who would do as well', () => {
    const routes = findRoutes(index, ask(SPARK, 'Kayn, Neeko'));
    expect(routes).toHaveLength(3);
    const buys = routes.map((r) => r.buys.map((b) => b.id));
    expect(new Set(buys.flat()).size).toBe(6);
    expect(routes.some((r) => r.buys.some((b) => b.or.length))).toBe(true);
    for (const { team, buys } of routes) {
      expect(active(team)).toBeGreaterThanOrEqual(TRAITS_NEEDED);
      for (const { id, or } of buys)
        for (const other of or)
          expect(active(team.map((u) => (u === id ? other : u)))).toBeGreaterThanOrEqual(
            TRAITS_NEEDED
          );
    }
  });

  test('no pair the shop sells does it when a route takes three', () => {
    const board = 'Viego, Briar, Katarina, Camille, Kayn, Yone, Swain, Olaf';
    const routes = findRoutes(index, ask(board));
    expect(routes[0].buys).toHaveLength(3);
    const own = ids(board);
    const pool = index.units
      .filter((u) => u.cost <= 5 && !unlockable.has(u.id) && !own.includes(u.id))
      .map((u) => u.id);
    // Two buys fill nine places with one of the eight sitting out. The second completes no more
    // traits than it has, and that's too few whoever the first is.
    const most = Math.max(...pool.map((u) => index.unit(u)!.traits.length));
    const afterOne = own.flatMap((out) =>
      pool.map((first) => active([...own.filter((u) => u !== out), first]))
    );
    expect(Math.max(...afterOne) + most).toBeLessThan(TRAITS_NEEDED);
  });

  test('a champion kept on never sits out', () => {
    const pinned = new Set([id('Nidalee'), id('Garen')]);
    const routes = findRoutes(index, ask(AHRI, 'Lucian, Kayn, Mel', { pinned }));
    expect(routes.length).toBeGreaterThan(0);
    for (const { sits } of routes) expect(sits.some((u) => pinned.has(u))).toBe(false);
  });

  test('a board that has nine already needs nothing', () => {
    const [route] = findRoutes(index, ask(AHRI, 'Lucian, Kayn, Mel'));
    const done = ask(names(route.team).join(', '), 'Bard');
    expect(findRoutes(index, done)).toEqual([
      { buys: [], bench: [], sits: [], team: done.board as string[], gains: [], losses: [] },
    ]);
  });

  test('a two-star K/DA champion counts twice, as the planner tallies them', () => {
    const board = ask(AHRI, 'Lucian, Kayn, Mel');
    const held = new Map(board.held).set(id('Leona'), 2);
    const [route] = findRoutes(index, { ...board, held });
    expect(route.buys).toHaveLength(1);
    expect(active(route.team)).toBeLessThan(TRAITS_NEEDED);
    expect(active(route.team, held)).toBeGreaterThanOrEqual(TRAITS_NEEDED);
  });

  test('who would do as well does so without the bench a route leaves out', () => {
    const board = 'Yuumi, Neeko, Tibbers, Evelynn, Lux, Alune, Aurora';
    const wide = ask(board, 'Twisted Fate, Dr. Mundo, Sona, Illaoi', { slots: 12 });
    const held = new Map(wide.held).set(id('Evelynn'), 2);
    for (const { team, buys } of findRoutes(index, { ...wide, held }))
      for (const { id, or } of buys)
        for (const other of or)
          expect(active([...team.filter((u) => u !== id), other], held)).toBeGreaterThanOrEqual(
            TRAITS_NEEDED
          );
  });

  test('a second copy counts for nothing and gives up its place first', () => {
    const alone = findRoutes(index, ask(SPARK, 'Kayn, Neeko'));
    const twice = findRoutes(index, ask(`${SPARK}, Lux`, 'Kayn, Neeko'));
    expect(twice[0].buys).toHaveLength(alone[0].buys.length);
    expect(twice[0].sits).toContain(id('Lux'));
    expect(twice[0].team.filter((u) => u === id('Lux')).length).toBeLessThanOrEqual(1);
    expect(twice[0].team.length).toBeLessThanOrEqual(9);
  });

  test('an emblem and another slot both count', () => {
    const few = (more: Partial<RouteAsk>) => findRoutes(index, ask(AHRI, '', more))[0].buys.length;
    const jazz = index.units.find((u) => u.id === SMEECH)!.traits[0];
    expect(few({ bonus: [jazz] })).toBeLessThan(few({}));
    expect(few({ slots: 11 })).toBeLessThan(few({}));
  });

  test('nobody locked is to be bought, nor Smeech himself, wherever he stands', () => {
    const routes = findRoutes(index, ask(`${SPARK}, Smeech`, 'Kayn, Neeko'));
    expect(routes).toHaveLength(3);
    for (const { buys, team } of routes) {
      for (const { id, or } of buys) expect([id, ...or].some((u) => unlockable.has(u))).toBe(false);
      expect(team).not.toContain(SMEECH);
    }
  });
});
