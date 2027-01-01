// Event subscriptions tied to a component's life.
import { onBeforeUnmount } from 'vue';
import type { Events } from './contract';
import { listen } from './ipc';

/** Takes a listener's stop function, when it is set up; resolves then. */
type Keep = (subscription: Promise<() => void>) => Promise<void>;

/**
 * Call in setup. What it returns holds a subscription until the component unmounts; one set up
 * after that stops at once, and one that fails is dropped.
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
      // A screen still works without its events.
    }
  };
}

/** Call in setup. Hears an event from Rust until the component unmounts; resolves once it does. */
export function useEvent<E extends keyof Events>(event: E, hear: (payload: Events[E]) => void) {
  return useSubscriptions()(listen(event, hear));
}
