// For tests: a composable runs inside a real component's setup, on a renderer with no DOM, so its
// lifecycle hooks register and run as they do in the app; and promises are settled by hand.
import { createRenderer, defineComponent, h } from 'vue';

const { createApp } = createRenderer<object, object>({
  insert: () => undefined,
  remove: () => undefined,
  createElement: () => ({}),
  createText: () => ({}),
  createComment: () => ({}),
  setText: () => undefined,
  setElementText: () => undefined,
  parentNode: () => null,
  nextSibling: () => null,
  patchProp: () => undefined,
});

/** Mounts a component whose setup returns `setup()`'s result; `unmount` runs its unmount hooks. */
export function mountSetup<T>(setup: () => T): { result: T; unmount: () => void } {
  let result!: T;
  const app = createApp(
    defineComponent({
      setup() {
        result = setup();
        return () => h('div');
      },
    })
  );
  app.mount({});
  return { result, unmount: () => app.unmount() };
}

/** A promise settled by hand. */
export function pending<T>() {
  let resolve!: (value: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/** Lets everything already settled run its course. */
export const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
