// `bun test`. Which questions the worker is sent, and what becomes of the others.
import { expect, test } from 'bun:test';
import pack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from '../catalog';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import { workerFinder } from './routeFinder';
import type { Route, RouteAsk } from './routes';
import type { RouteJob } from './routesWorker';

const index = new CatalogIndex(catalogFromSetpack(pack as SetPackJson));

test('only the newest question waits, and a worker that fails is started again', async () => {
  const sent: RouteJob[] = [];
  const workers: Worker[] = [];
  const finder = workerFinder(() => {
    const worker = { postMessage: (job: RouteJob) => sent.push(job), terminate: () => undefined };
    workers.push(worker as unknown as Worker);
    return workers.at(-1)!;
  });
  const ask = (slots: number): RouteAsk => ({
    board: [],
    held: new Map(),
    bonus: [],
    pinned: new Set(),
    slots,
  });
  const slots = () => sent.flatMap((job) => ('ask' in job ? [job.ask.slots] : []));
  const answer = (routes: Route[]) =>
    workers.at(-1)!.onmessage!({ data: { routes } } as MessageEvent);

  const [first, second, third] = [9, 10, 11].map((n) => finder.find(index, ask(n)));
  expect(await second).toBeNull();
  expect(slots()).toEqual([9]);
  const routes: Route[] = [];
  answer(routes);
  expect(await first).toBe(routes);
  expect(slots()).toEqual([9, 11]);

  workers[0].onerror!({ message: 'out of memory' } as ErrorEvent);
  expect(await third).toBeNull();
  const again = finder.find(index, ask(12));
  expect(workers).toHaveLength(2);
  expect(sent.filter((job) => 'catalog' in job)).toHaveLength(2);
  answer(routes);
  expect(await again).toBe(routes);
});
