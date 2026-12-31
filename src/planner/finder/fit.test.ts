// `bun test`. When the planner's board is asked about, and which of the changes show.
import { expect, test } from 'bun:test';
import { shallowRef } from 'vue';
import setpack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { mountSetup, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import { useFit } from './fit';
import type { PlanView } from '../planView';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import type { Fit, Levels, OverviewPack, Term } from '../contract/statsTypes';
import type { TermHit } from './termSearch';
import { itemTerm, unitTerm } from '../terms';

const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
const [yorick, ...team] = index.units.slice(0, 5).map((u) => u.id);
const replaces = team.map((unit_id, i) => ({ unit_id, delta: i / 10, games: 50 }));
const joins = { delta: 0.2, games: 80 };

function setup(answer: Fit, on: readonly string[] = team) {
  const asked: unknown[][] = [];
  const question = shallowRef<Term[]>([]);
  const hit = shallowRef<TermHit | undefined>();
  const levels = shallowRef<Levels | null>(null);
  const plan = shallowRef({ copies: new Map(on.map((id) => [id, 1])) } as unknown as PlanView);
  const changes = mountSetup(() =>
    useFit({
      plan: () => plan.value,
      pack: shallowRef({ explorer_boards: 'boards' } as OverviewPack),
      bridge: {
        fit: async (...ask) => {
          asked.push(ask);
          return answer;
        },
      },
      finder: { question, hit, levels },
    })
  ).result;
  return { asked, question, hit, levels, plan, changes };
}

test('a champion searched alone has the best swaps on the board, then joining it', async () => {
  const s = setup({ joins, replaces });
  await settled();
  expect(s.asked).toEqual([]);
  s.question.value = [unitTerm(index, yorick)];
  await settled();
  expect(s.asked).toEqual([[[...team].sort(), yorick, null]]);
  expect(s.changes.value.map((c) => [c.out, c.size])).toEqual([
    [team[0], 4],
    [team[1], 4],
    [null, 5],
  ]);
  s.levels.value = { from: 8, to: 8 };
  await settled();
  expect(s.asked[1][2]).toEqual({ from: 8, to: 8 });
});

test('without anyone joining, one more swap shows', async () => {
  const s = setup({ joins: null, replaces });
  s.question.value = [unitTerm(index, yorick)];
  await settled();
  expect(s.changes.value.map((c) => c.out)).toEqual(team.slice(0, 3));
});

test('nothing for one on the board, an empty board, more terms or a comp named', async () => {
  const term = unitTerm(index, yorick);
  const empty = setup({ joins, replaces }, []);
  empty.question.value = [term];
  const s = setup({ joins, replaces });
  s.question.value = [term, itemTerm(index, 'DA_ThiefsGloves')];
  await settled();
  s.question.value = [term];
  s.hit.value = { term, comp: 'c' } as TermHit;
  await settled();
  expect([empty.asked, s.asked]).toEqual([[], []]);

  s.hit.value = undefined;
  await settled();
  expect(s.changes.value).toHaveLength(3);
  // Once it's there, there is nothing left to say.
  s.plan.value = { copies: new Map([[yorick, 1]]) } as unknown as PlanView;
  await settled();
  expect(s.changes.value).toEqual([]);
});
