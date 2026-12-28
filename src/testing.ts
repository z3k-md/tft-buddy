// For tests: runs a composable inside a real component's setup, on a renderer with no DOM, so
// its lifecycle hooks register and run as they do in the app.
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
