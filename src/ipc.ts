// Calls to Rust and events from it, held to the types in contract.ts.
import { invoke as call, type InvokeArgs } from '@tauri-apps/api/core';
import { listen as listenTo, type UnlistenFn } from '@tauri-apps/api/event';
import type { Commands, Events } from './contract';

export type Args<C extends keyof Commands> = Parameters<Commands[C]>;
export type Answer<C extends keyof Commands> = ReturnType<Commands[C]>;

/** Told of each round trip: how long it took and when it began, in the page's ms. */
type Timed = (command: keyof Commands, took: number, began: number) => void;
let timed: Timed | null = null;
/** Has every call from now on timed (perf.ts), or none. */
export const timeCalls = (to: Timed | null) => void (timed = to);

/** Calls a command. */
export async function invoke<C extends keyof Commands>(
  command: C,
  ...[args]: Args<C>
): Promise<Answer<C>> {
  const began = performance.now();
  try {
    return await call<Answer<C>>(command, args as InvokeArgs | undefined);
  } finally {
    timed?.(command, performance.now() - began, began);
  }
}

/** Hears an event for as long as the page lives, or until the answer is called. */
export const listen = <E extends keyof Events>(
  event: E,
  hear: (payload: Events[E]) => void
): Promise<UnlistenFn> => listenTo<Events[E]>(event, ({ payload }) => hear(payload));
