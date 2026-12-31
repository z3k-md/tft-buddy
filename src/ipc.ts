// Calls to Rust and events from it, held to the types in contract.ts.
import { invoke, type InvokeArgs } from '@tauri-apps/api/core';
import { listen as listenTo, type UnlistenFn } from '@tauri-apps/api/event';
import type { Commands, Events } from './contract';

export type Args<C extends keyof Commands> = Parameters<Commands[C]>;
export type Answer<C extends keyof Commands> = ReturnType<Commands[C]>;

/** Calls a command, untimed: perf.ts has the `invoke` for everything the log should see. */
export const send = <C extends keyof Commands>(command: C, ...[args]: Args<C>) =>
  invoke<Answer<C>>(command, args as InvokeArgs | undefined);

/** Hears an event for as long as the page lives, or until the answer is called. */
export const listen = <E extends keyof Events>(
  event: E,
  hear: (payload: Events[E]) => void
): Promise<UnlistenFn> => listenTo<Events[E]>(event, ({ payload }) => hear(payload));
