import { expect, test } from 'bun:test';
import { computed, ref, watchEffect } from 'vue';
import { whileShown } from './shown';

test('what is hidden holds still, and catches up when it shows', () => {
  const shown = ref(true);
  const typed = ref('a');
  const loud = computed(() => typed.value.toUpperCase());
  const view = whileShown(() => shown.value, { typed, loud, add: () => (typed.value += 'b') });
  let drawn = '';
  watchEffect(() => (drawn = view.typed.value + view.loud.value), { flush: 'sync' });
  view.add();
  expect(drawn).toBe('abAB');

  shown.value = false;
  view.add();
  view.add();
  expect(drawn).toBe('abAB');
  expect(view.typed.value).toBe('ab');

  shown.value = true;
  expect(drawn).toBe('abbbABBB');
});

test('what was nothing as it was hidden stays nothing', () => {
  const shown = ref(true);
  const hit = ref<string>();
  const view = whileShown(() => shown.value, { hit });
  expect(view.hit.value).toBeUndefined();
  shown.value = false;
  hit.value = 'Kayle';
  expect(view.hit.value).toBeUndefined();
  shown.value = true;
  expect(view.hit.value).toBe('Kayle');
});

test('hidden, nothing is worked out for it', () => {
  const shown = ref(true);
  const typed = ref(0);
  let runs = 0;
  const costly = computed(() => (runs++, typed.value));
  const view = whileShown(() => shown.value, { costly });
  watchEffect(() => view.costly.value, { flush: 'sync' });
  shown.value = false;
  for (let i = 0; i < 5; i++) typed.value++;
  expect(runs).toBe(1);
});
