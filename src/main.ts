import { createApp, type Component } from 'vue';
import '@fontsource/cinzel/latin-700.css';
import './styles.css';
import { HAS_BACKEND } from './api';
import { watchPerformance } from './perf';

// Each window loads this page with its own view: the overlay (shop marks), their tick boxes, the
// floating button, the planner panel over the game, the plan strip, the Collab badge, the card that counts down to an
// update, and in dev builds the stats window. The app has no window of its own.
const view = new URLSearchParams(location.search).get('view');

// No browser menu (Back, Refresh, Print) anywhere, text fields and dev builds included: a
// right-click does only what a component handles itself (`@contextmenu.prevent`). DevTools still
// opens with F12 or Ctrl+Shift+I in dev builds.
window.addEventListener('contextmenu', (event) => event.preventDefault());

function mount(component: Component, transparent = false) {
  if (transparent) document.documentElement.classList.add('overlay');
  const app = createApp(component);
  if (HAS_BACKEND) watchPerformance(app);
  app.mount('#app');
}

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
  void load().then((m) => mount(m.default, true));
  if (import.meta.env.DEV && HAS_BACKEND && view === 'panel')
    void import('./panel/shots').then((m) => m.tellChanges());
} else if (import.meta.env.DEV) {
  // A plain browser (`bun run vite`): the planner with a mock backend.
  void import('./planner/mock/MockHarness.vue').then((m) => mount(m.default));
}
