// The app's planner, compiled to WebAssembly (crates/harness, which says how a call crosses).
// scripts/wasm.ts builds it.
import type { Args, Answer } from '../../ipc';
import type { Commands, Plan, PlanUnit } from '../../contract';

export interface Start {
  /** A set pack (data/setpack.json is the one used when null). */
  pack: unknown;
  /** The first is up. */
  plans: Plan[];
  /** Who stands on the board in the game, which Snapshot copies. */
  fielded: PlanUnit[];
}

const file = new URL(
  '../../../target/wasm32-unknown-unknown/harness/buddy_harness.wasm',
  import.meta.url
);
const module = await WebAssembly.compileStreaming(fetch(file));

/** Starts a planner, and gives back what asks it a command. A refusal is thrown, as is a panic. */
export function startPlanner(start: Start) {
  const { exports } = new WebAssembly.Instance(module);
  const { memory, buffer, call, panicked } = exports as {
    memory: WebAssembly.Memory;
    buffer: (length: number) => number;
    call: () => number;
    panicked: () => number;
  };
  const inside = (length: number) => {
    // First: making room may move the memory.
    const at = buffer(length);
    return new Uint8Array(memory.buffer, at, length);
  };
  const text = (length: number) => new TextDecoder().decode(inside(length));
  const answered = () => {
    try {
      return call();
    } catch (trap) {
      throw new Error(text(panicked()), { cause: trap });
    }
  };
  const ask = (command: string, args?: unknown): unknown => {
    const asked = new TextEncoder().encode(JSON.stringify([Date.now(), { command, args }]));
    inside(asked.length).set(asked);
    const answer = JSON.parse(text(answered()));
    if ('Err' in answer) throw answer.Err;
    return answer.Ok;
  };
  ask('start', start);
  return ask as <C extends keyof Commands>(command: C, ...args: Args<C>) => Answer<C>;
}
