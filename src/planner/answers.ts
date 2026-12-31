// Questions Rust answers from the ranked boards.
import { ref, shallowRef, watch, type Ref } from 'vue';
import { errorText } from '../errors';

/** Rust's answer to `question` from the ranked boards, asked for while `active`. The last one stays
 * up while the next is worked out, and a few are kept, by `keyOf` their question, for as long as
 * `boards` names the same ones. */
export function useAnswers<Q, A>(
  ask: (question: Q) => Promise<A>,
  question: () => Q,
  keyOf: (question: Q) => string,
  boards: () => string | null,
  active: Ref<boolean>
) {
  const cache = new Map<string, A>();
  const result = shallowRef<A | null>(null);
  const error = ref('');
  const busy = ref(false);
  const attempt = ref(0);
  /** Settles once no question is being worked out: they go one at a time, the latest next. */
  let asked: Promise<unknown> = Promise.resolve();
  watch(
    [() => keyOf(question()), attempt, boards, active],
    async ([id, , from, on], previous, onCleanup) => {
      if (previous[2] !== from) cache.clear();
      if (!on) {
        busy.value = false;
        return;
      }
      // As it is now: by its turn it may have changed.
      const now = question();
      let current = true;
      onCleanup(() => (current = false));
      error.value = '';
      // An answer can be null, and is kept like any other.
      const known = cache.has(id);
      busy.value = !known;
      if (known) {
        result.value = cache.get(id)!;
        return;
      }
      try {
        await asked;
        if (!current) return;
        const asking = ask(now);
        asked = asking.catch(() => undefined);
        const answer = await asking;
        // New boards may have come while it was on its way.
        if (boards() === from) {
          cache.set(id, answer);
          if (cache.size > 20) cache.delete(cache.keys().next().value!);
        }
        if (!current) return;
        result.value = answer;
      } catch (e) {
        if (!current) return;
        result.value = null;
        error.value = errorText(e);
      }
      busy.value = false;
    },
    { immediate: true }
  );
  return { result, error, busy, retry: () => attempt.value++ };
}
