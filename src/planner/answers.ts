// Questions Rust answers from the ranked boards.
import { ref, shallowRef, watch, type Ref } from 'vue';
import { errorText } from '../errors';

/** Rust's answer to `question` from the ranked boards. The last one stays up while the next is worked
 * out, and a few are kept. */
export function useAnswers<Q, A>(options: {
  /** Plain data: two that read the same as JSON are one. */
  question: () => Q;
  ask: (question: Q) => Promise<A>;
  /** Names the boards: an answer is from the ones there were as it was asked. */
  boards: () => string | null;
  /** Nothing is asked otherwise. */
  active: Readonly<Ref<boolean>>;
}) {
  const { question, ask, boards, active } = options;
  const kept = new Map<string, A>();
  const result = shallowRef<A | null>(null);
  const error = ref('');
  const busy = ref(false);
  const attempt = ref(0);
  /** Settles once no question is being worked out: they go one at a time, the latest next. */
  let asked: Promise<unknown> = Promise.resolve();
  watch(
    [() => JSON.stringify([boards(), question()]), active, attempt],
    async ([id, on], _, onCleanup) => {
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
      busy.value = !kept.has(id);
      try {
        // This one may be among those on their way: asked, left and come back to.
        if (busy.value) await asked;
        if (!current) return;
        if (!kept.has(id)) {
          const asking = ask(now);
          asked = asking.catch(() => undefined);
          kept.set(id, await asking);
          if (kept.size > 20) kept.delete(kept.keys().next().value!);
        }
        if (!current) return;
        result.value = kept.get(id)!;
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
