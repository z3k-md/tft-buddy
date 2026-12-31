// The route search (routes.ts) off the page's thread: a hard board can take a second or two.
import { CatalogIndex } from '../catalog';
import { findRoutes, type Route, type RouteAsk } from './routes';
import type { Catalog } from '../contract/types';

/** What the worker is sent: the catalog to search from here on, or a question. */
export type RouteJob = { catalog: Catalog; unlockable: ReadonlySet<string> } | { ask: RouteAsk };

export interface RouteAnswer {
  routes: Route[];
}

let index: CatalogIndex | null = null;

self.onmessage = ({ data }: MessageEvent<RouteJob>) => {
  if ('catalog' in data) index = new CatalogIndex(data.catalog, data.unlockable);
  else if (index) {
    const answer: RouteAnswer = { routes: findRoutes(index, data.ask) };
    self.postMessage(answer);
  }
};
