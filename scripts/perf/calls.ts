import type { Sum } from './log';

/** Where a histogram's slot starts, ms (crates/perf/src/spread.rs). */
export function slotStart(slot: number): number {
  const us = slot < 8 ? slot : (8 + (slot % 8)) * 2 ** (Math.floor(slot / 8) - 1);
  return us / 1000;
}
const slotMiddle = (slot: number) => (slotStart(slot) + slotStart(slot + 1)) / 2;

/** Every call of a step: what they took, ms, and how their clock times were spread. */
export class Calls {
  n = 0;
  wall = 0;
  /** With the steps inside it; null when only the clock was read. */
  cpu: number | null = null;
  /** Without them. */
  self = 0;
  max = 0;
  /** How many by slot. Empty when the log has no histograms: what comes of them is then null. */
  private slots = new Map<number, number>();

  static of(l: Sum): Calls {
    const calls = new Calls();
    calls.n = l.n;
    calls.wall = l.wall_ms;
    calls.cpu = l.cpu_ms ?? null;
    calls.self = l.self_cpu_ms ?? 0;
    calls.max = l.max_ms;
    const h = l.h ?? [];
    for (let i = 0; i < h.length; i += 2) calls.slots.set(h[i], h[i + 1]);
    return calls;
  }

  add(c: Calls) {
    this.n += c.n;
    this.wall += c.wall;
    if (c.cpu !== null) this.cpu = (this.cpu ?? 0) + c.cpu;
    this.self += c.self;
    this.max = Math.max(this.max, c.max);
    for (const [slot, n] of c.slots) this.slots.set(slot, (this.slots.get(slot) ?? 0) + n);
  }

  get wallEach(): number | null {
    return this.n ? this.wall / this.n : null;
  }
  get cpuEach(): number | null {
    return this.cpu === null ? null : this.cpu / this.n;
  }
  get p50(): number | null {
    return this.percentile(0.5);
  }
  get p95(): number | null {
    return this.percentile(0.95);
  }

  /** The time below which `share` of the calls took. */
  private percentile(share: number): number | null {
    if (!this.slots.size) return null;
    const slots = [...this.slots].sort((a, b) => a[0] - b[0]);
    let left = share * slots.reduce((a, [, n]) => a + n, 0);
    for (const [slot, n] of slots) {
      left -= n;
      if (left <= 0) return Math.min(slotMiddle(slot), this.max);
    }
    return this.max;
  }

  /** The share of calls that took less than `ms`, percent. */
  within(ms: number): number | null {
    if (!this.slots.size) return null;
    let [all, under] = [0, 0];
    for (const [slot, n] of this.slots) {
      all += n;
      if (slotMiddle(slot) < ms) under += n;
    }
    return (under / all) * 100;
  }

  /** Of gaps: how long something that comes at any time waits for the end of the one it falls in,
   * on average. It falls in a long one more often. */
  untilNext(): number | null {
    if (!this.slots.size) return null;
    let [all, squares] = [0, 0];
    for (const [slot, n] of this.slots) {
      all += n * slotMiddle(slot);
      squares += n * slotMiddle(slot) ** 2;
    }
    return squares / (2 * all);
  }
}
