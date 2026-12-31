// Event subscriptions tied to a component's life: each stops when the component unmounts,
// including one still being set up then.
import { onBeforeUnmount } from 'vue';
import type { Events } from './contract';
import { listen } from './ipc';

/** Holds a subscription until unmount; resolves once it is held (or dropped). */
export type Keep = (subscription: Promise<() => void>) => Promise<void>;

/**
 * Call in setup. `keep` holds a subscription (a listener's stop function, when it is set up)
 * until the component unmounts; one that resolves after the unmount stops at once. One that
 * fails is dropped: a screen still works without its events.
 */
export function useSubscriptions(): Keep {
  const stops: (() => void)[] = [];
  let unmounted = false;
  onBeforeUnmount(() => {
    unmounted = true;
    stops.splice(0).forEach((stop) => stop());
  });
  return async (subscription) => {
    try {
      const stop = await subscription;
      if (unmounted) stop();
      else stops.push(stop);
    } catch {
      // Without its events the screen works as before they came.
    }
  };
}

/** Call in setup. Hears an event from Rust until the component unmounts; resolves once it does. */
export function useEvent<E extends keyof Events>(event: E, hear: (payload: Events[E]) => void) {
  return useSubscriptions()(listen(event, hear));
}
