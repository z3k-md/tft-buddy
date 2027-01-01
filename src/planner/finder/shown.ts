// What a hidden tab is given: the tabs stay alive to keep their place, and one that isn't shown
// would redraw with every key typed.
import { computed, isRef, type Ref } from 'vue';

/** `T` as a tab reads it. */
export type Shown<T> = {
  readonly [K in keyof T]: T[K] extends Ref<infer V> ? Readonly<Ref<V>> : T[K];
};

/** `of` with its refs held at what they last were while `shown` is false; they catch up once it's
 * true again. */
export function whileShown<T extends object>(shown: () => boolean, of: T): Shown<T> {
  const hold = (ref: Ref<unknown>) => {
    // In an object: what it last was can be undefined.
    const last = computed<{ value: unknown }>((kept) =>
      shown() || !kept ? { value: ref.value } : kept
    );
    return computed(() => last.value.value);
  };
  const held = Object.entries(of).map(([key, value]) => [key, isRef(value) ? hold(value) : value]);
  return Object.fromEntries(held) as Shown<T>;
}
