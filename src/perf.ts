// What a window times itself while performance logging is on (src-tauri/src/dev/perf.rs): how long
// components take to render, frames that ran long and the script behind them, how long an input
// took to show, how long after a frame of the game what answers it was painted, and round trips to
// Rust. Rust asks for them as each window of the log ends (`perf://beat`); before the first ask and after the log
// closes, nothing is watched.
import { invoke as send, type InvokeArgs } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { App } from 'vue';

type Kind = 'render' | 'slow_frame' | 'input' | 'call' | 'paint';

/** On what Rust sends in answer to a frame of the game, while the log is open. */
export interface Timing {
  what: string;
  /** When the game's frame was captured, Unix ms. */
  captured_ms: number;
}

interface Span {
  kind: Kind;
  what: string;
  /** How long each took and, once sent, how long ago it began, ms. */
  calls: [number, number][];
}

/** Chromium's long animation frames, which lib.dom doesn't have. */
interface LongFrame extends PerformanceEntry {
  scripts?: { duration: number; invoker: string; sourceFunctionName: string }[];
}

/** Calls kept of one thing between two asks. */
const MOST = 2000;

/** Collects timings between asks. */
export class Timings {
  private spans = new Map<string, Span>();

  add(kind: Kind, what: string, took: number, began: number) {
    const key = `${kind} ${what}`;
    let span = this.spans.get(key);
    if (!span) this.spans.set(key, (span = { kind, what, calls: [] }));
    if (span.calls.length < MOST) span.calls.push([took, began]);
  }

  /** Files a performance entry under what it measured; one of no interest is left out. */
  entry(e: PerformanceEntry) {
    if (e.entryType === 'measure') {
      // Vue's own, while `config.performance` is on: "<HexBoard> patch".
      const vue = /^\W*<(.+)> (\w+)$/.exec(e.name);
      if (vue) this.add('render', `${vue[1]} ${vue[2]}`, e.duration, e.startTime);
    } else if (e.entryType === 'event') {
      this.add('input', e.name, e.duration, e.startTime);
    } else if (e.entryType === 'long-animation-frame') {
      const scripts = (e as LongFrame).scripts ?? [];
      const worst = scripts.reduce<(typeof scripts)[0] | null>(
        (a, b) => (a && a.duration >= b.duration ? a : b),
        null
      );
      const what = worst?.sourceFunctionName || worst?.invoker || 'no script';
      this.add('slow_frame', what, e.duration, e.startTime);
    }
  }

  /** Everything since the last take, with how long before `now` each began. */
  take(now: number): Span[] {
    const all = [...this.spans.values()].map((s) => ({
      ...s,
      calls: s.calls.map(([took, began]): [number, number] => [round(took), round(now - began)]),
    }));
    this.spans.clear();
    return all;
  }
}

const round = (ms: number) => Math.round(ms * 100) / 100;

let timings: Timings | null = null;

/** Calls a command, timing the round trip while the log is open. */
export async function invoke<T>(command: string, args?: InvokeArgs): Promise<T> {
  if (!timings) return send<T>(command, args);
  const began = performance.now();
  try {
    return await send<T>(command, args);
  } finally {
    timings?.add('call', command, performance.now() - began, began);
  }
}

/** Times how long after its frame of the game this came, and was painted: the page's part of it, as
 * the screen shows it a frame or two later. Call it once what came is in the page's state. */
export function timePaint(timing?: Timing) {
  if (!timing) return;
  const note = (when: string) => {
    const took = Date.now() - timing.captured_ms;
    timings?.add('paint', `${timing.what} ${when}`, took, performance.now() - took);
  };
  note('came');
  const painted = new MessageChannel();
  painted.port1.onmessage = () => {
    note('painted');
    painted.port1.close();
  };
  // A message sent before a paint comes in after it.
  requestAnimationFrame(() => painted.port2.postMessage(null));
}

/** Times this window whenever a log is open. */
export function watchPerformance(app: App) {
  let observers: PerformanceObserver[] = [];

  const start = () => {
    const into = (timings = new Timings());
    app.config.performance = true;
    const watch = (options: PerformanceObserverInit & { durationThreshold?: number }) => {
      if (!PerformanceObserver.supportedEntryTypes.includes(options.type ?? '')) return;
      const observer = new PerformanceObserver((list) =>
        list.getEntries().forEach((e) => into.entry(e))
      );
      observer.observe(options);
      observers.push(observer);
    };
    watch({ type: 'measure' });
    watch({ type: 'long-animation-frame' });
    // The least it can be told: two frames at 120 Hz.
    watch({ type: 'event', durationThreshold: 16 });
  };

  const stop = () => {
    observers.forEach((o) => o.disconnect());
    observers = [];
    app.config.performance = false;
    timings = null;
  };

  listen<boolean>('perf://beat', ({ payload: on }) => {
    if (!on) return stop();
    if (!timings) return start();
    const spans = timings.take(performance.now());
    if (spans.length) send('perf_ui', { spans }).catch(() => undefined);
  }).catch(() => undefined);
}
