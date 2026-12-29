// The route search (routes.ts) off the page's thread: a hard board can take a third of a second.
import { CatalogIndex } from './catalog';
import { findRoutes, type Route, type RouteAsk } from './routes';
import type { Catalog } from './types';

/** What the worker is sent: the catalog to search from here on, or a question. */
export type RouteJob =
  { catalog: Catalog; unlockable: ReadonlySet<string> } | { n: number; ask: RouteAsk };

export interface RouteAnswer {
  n: number;
  routes: Route[];
}

let index: CatalogIndex | null = null;

self.onmessage = ({ data }: MessageEvent<RouteJob>) => {
  if ('catalog' in data) index = new CatalogIndex(data.catalog, data.unlockable);
  else if (index) {
    const answer: RouteAnswer = { n: data.n, routes: findRoutes(index, data.ask) };
    self.postMessage(answer);
  }
};
