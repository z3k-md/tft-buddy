import { createApp, type Component } from 'vue';
import '@fontsource/cinzel/latin-700.css';
import './styles.css';
import { watchPerformance } from './perf';

// Each window over the game loads this page with its own view. The app has no other window.
const view = new URLSearchParams(location.search).get('view');

// No browser menu (Back, Refresh, Print) anywhere, text fields and dev builds included: a
// right-click does only what a component handles itself (`@contextmenu.prevent`). DevTools still
// opens with F12 or Ctrl+Shift+I in dev builds.
window.addEventListener('contextmenu', (event) => event.preventDefault());

const VIEWS: Record<string, () => Promise<{ default: Component }>> = {
  overlay: () => import('./overlay/OverlayView.vue'),
  button: () => import('./button/ButtonView.vue'),
  ticks: () => import('./ticks/TicksView.vue'),
  strip: () => import('./strip/StripView.vue'),
  collab: () => import('./collab/BadgeView.vue'),
  stats: () => import('./stats/StatsView.vue'),
  update: () => import('./update/UpdateView.vue'),
  panel: () => import('./panel/PanelView.vue'),
};
const load = VIEWS[view ?? ''];
if (load) {
  void load().then(({ default: component }) => {
    document.documentElement.classList.add('overlay');
    const app = createApp(component);
    watchPerformance(app);
    app.mount('#app');
  });
  if (import.meta.env.DEV && view === 'panel')
    void import('./panel/shots').then((m) => m.tellChanges());
} else if (import.meta.env.DEV) {
  // A plain browser (`bun run vite`): the planner with a mock backend.
  void import('./planner/mock/MockHarness.vue').then((m) => createApp(m.default).mount('#app'));
}
