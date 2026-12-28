import { createApp, type Component } from 'vue';
import '@fontsource/cinzel/latin-700.css';
import './styles.css';
import { HAS_BACKEND } from './api';
import { watchPerformance } from './perf';

// Each window loads this page with its own view: the overlay (shop marks), their tick boxes, the
// floating button, the planner panel over the game, the plan strip, and in dev builds the stats
// window. The app has no window of its own.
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

if (view === 'overlay') {
  void import('./overlay/OverlayView.vue').then((m) => mount(m.default, true));
} else if (view === 'button') {
  void import('./button/ButtonView.vue').then((m) => mount(m.default, true));
} else if (view === 'ticks') {
  void import('./ticks/TicksView.vue').then((m) => mount(m.default, true));
} else if (view === 'strip') {
  void import('./strip/StripView.vue').then((m) => mount(m.default, true));
} else if (view === 'stats') {
  void import('./stats/StatsView.vue').then((m) => mount(m.default, true));
} else if (view === 'panel') {
  void import('./panel/PanelView.vue').then((m) => mount(m.default, true));
} else if (import.meta.env.DEV) {
  // A plain browser (`bun run vite`): the planner with a mock backend.
  void import('./planner/MockHarness.vue').then((m) => mount(m.default));
}
