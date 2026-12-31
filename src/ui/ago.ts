// How long ago something was, in a line that keeps up.
import { onActivated, onBeforeUnmount, onDeactivated, onMounted, ref } from 'vue';

/** "just now", "12 min ago", "3 h ago", "2 d ago". */
export function ago(ms: number, now: number): string {
  const min = Math.floor((now - ms) / 60_000);
  if (min < 1) return 'just now';
  if (min < 60) return `${min} min ago`;
  const h = Math.floor(min / 60);
  if (h < 48) return `${h} h ago`;
  return `${Math.floor(h / 24)} d ago`;
}

/** The time, ticking once a minute. Call in setup. */
export function useNow() {
  const now = ref(Date.now());
  let timer = 0;
  const stop = () => window.clearInterval(timer);
  function start() {
    stop();
    timer = window.setInterval(() => (now.value = Date.now()), 60_000);
  }
  onMounted(start);
  onBeforeUnmount(stop);
  // In a view that's kept while away, it stops there.
  onActivated(() => {
    now.value = Date.now();
    start();
  });
  onDeactivated(stop);
  return now;
}
