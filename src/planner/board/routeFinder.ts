// Asks the worker that searches for routes (routesWorker.ts), started at the first question. One is
// worked on at a time, and only the newest waits its turn: a hard board's search can't be cut short.
import type { CatalogIndex } from '../catalog';
import type { Route, RouteAsk } from './routes';
import type { RouteAnswer, RouteJob } from './routesWorker';

/** Finds the routes for a board. */
export interface RouteFinder {
  /** Null when a newer question took its place, or the search failed. */
  find(index: CatalogIndex, ask: RouteAsk): Promise<Route[] | null>;
  stop(): void;
}

const startWorker = () =>
  new Worker(new URL('./routesWorker.ts', import.meta.url), { type: 'module' });

export function workerFinder(start: () => Worker = startWorker): RouteFinder {
  interface Question {
    index: CatalogIndex;
    ask: RouteAsk;
    answer: (routes: Route[] | null) => void;
  }
  let worker: Worker | null = null;
  let knows: CatalogIndex | null = null;
  let asked: Question | null = null;
  let next: Question | null = null;

  function send(job: RouteJob) {
    worker!.postMessage(job);
  }
  function ask(question: Question | null) {
    asked = question;
    if (!question) return;
    if (!worker) {
      worker = start();
      worker.onmessage = ({ data }: MessageEvent<RouteAnswer>) => done(data.routes);
      worker.onerror = (e) => {
        console.error('routes:', e.message);
        // The next question starts another.
        stop();
        done(null);
      };
    }
    if (knows !== question.index) {
      const { catalog, unlockable } = question.index;
      send({ catalog, unlockable });
      knows = question.index;
    }
    send({ ask: question.ask });
  }
  function done(routes: Route[] | null) {
    const answered = asked;
    const waiting = next;
    next = null;
    ask(waiting);
    answered?.answer(routes);
  }
  function stop() {
    worker?.terminate();
    worker = null;
    knows = null;
  }

  return {
    find: (index, question) =>
      new Promise((answer) => {
        const newest = { index, ask: question, answer };
        if (!asked) return ask(newest);
        next?.answer(null);
        next = newest;
      }),
    stop,
  };
}
