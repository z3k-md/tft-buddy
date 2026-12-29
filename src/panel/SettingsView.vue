<script setup lang="ts">
  // Settings, opened from the planner panel: a header and footer that stay put, and one line per
  // setting between them. The panel, which outlives it, passes in what's live.
  import { computed, onMounted, ref, toRaw } from 'vue';
  import { getSettings, HAS_BACKEND, quit, setSettings, type Settings, type Status } from '../api';
  import { errorText } from '../errors';
  import { MAC } from '../platform';
  import Glyph from '../planner/Glyph.vue';
  import { useNow } from '../planner/stats';
  import type { StatsOverview } from '../planner/statsTypes';
  import changelog from '../../CHANGELOG.md?raw';
  import { newest } from './changelog';
  import SettingChord from './SettingChord.vue';
  import SettingSample from './SettingSample.vue';
  import SettingSwitch from './SettingSwitch.vue';
  import SettingUpdate from './SettingUpdate.vue';
  import { readText, statsText } from './settingsText';

  const props = defineProps<{
    /** The app's status, once a second; null until the first. */
    status: Status | null;
    /** How the stats pack from the same server stands (src-tauri/src/stats.rs). */
    stats: StatsOverview | null;
  }>();
  defineEmits<{ close: [] }>();

  const release = newest(changelog);
  const notesOpen = ref(false);

  const settings = ref<Settings | null>(null);
  const error = ref('');
  /** The input an event came from. */
  const field = (e: Event) => e.target as HTMLInputElement;

  const clock = useNow();
  const serverText = computed(() => statsText(props.stats, clock.value));
  const read = computed(() => readText(props.status));

  onMounted(async () => {
    if (!HAS_BACKEND) return;
    try {
      settings.value = await getSettings();
    } catch (e) {
      error.value = errorText(e, JSON.stringify);
    }
  });

  /** Saves a change. Returns why it was refused, or ''. */
  async function change(edit: (s: Settings) => void): Promise<string> {
    if (!settings.value) return '';
    const next = structuredClone(toRaw(settings.value));
    edit(next);
    try {
      settings.value = await setSettings(next);
      return '';
    } catch (e) {
      // Put the refused control back as it was.
      settings.value = { ...settings.value };
      return errorText(e, JSON.stringify);
    }
  }
  async function save(edit: (s: Settings) => void) {
    error.value = await change(edit);
  }

  // The catalog server: TFT Buddy's own (saved as an empty address), another, or none ("off").
  type Server = 'own' | 'custom' | 'off';
  const SERVERS: [Server, string][] = [
    ['own', 'TFT Buddy'],
    ['custom', 'Custom'],
    ['off', 'Off'],
  ];
  /** Custom is picked, but no address typed yet: nothing is saved until there is one. */
  const naming = ref(false);
  const server = computed<Server>(() => {
    const url = settings.value?.server.server_url;
    if (naming.value) return 'custom';
    return !url ? 'own' : url === 'off' ? 'off' : 'custom';
  });
  /** The custom address as saved; empty for the other two. */
  const customUrl = computed(() => {
    const url = settings.value?.server.server_url ?? '';
    return url === 'off' ? '' : url;
  });
  function pickServer(next: Server) {
    if (next === server.value) return;
    naming.value = next === 'custom';
    if (next !== 'custom') void save((s) => (s.server.server_url = next === 'off' ? 'off' : ''));
  }
  async function nameServer(url: string) {
    await save((s) => (s.server.server_url = url));
    naming.value = false;
  }
</script>

<template>
  <div class="settings" role="dialog" aria-label="Settings">
    <header>
      <h2>Settings</h2>
      <button class="tool" title="Close (Esc)" aria-label="Close settings" @click="$emit('close')">
        <Glyph name="close" />
      </button>
    </header>

    <main>
      <p v-if="!HAS_BACKEND" class="meta">Settings need the app.</p>
      <template v-else-if="settings">
        <section>
          <h3>General</h3>
          <SettingChord
            class="item"
            label="Planner shortcut"
            :chord="settings.hotkey"
            :problem="status?.hotkey_problem ?? null"
            :save="(chord) => change((s) => (s.hotkey = chord))"
          />
          <SettingChord
            class="item"
            label="Snapshot shortcut"
            :chord="settings.board_hotkey"
            :problem="status?.board_hotkey_problem ?? null"
            :save="(chord) => change((s) => (s.board_hotkey = chord))"
          />
          <div class="item">
            <SettingSwitch
              class="row"
              :label="MAC ? 'Open at login' : 'Start with Windows'"
              :on="settings.start_with_windows ?? true"
              @set="(on) => save((s) => (s.start_with_windows = on))"
            />
          </div>
          <div class="item">
            <SettingSwitch
              class="row"
              label="Show planning strip"
              :on="settings.plan_strip"
              @set="(on) => save((s) => (s.plan_strip = on))"
            />
          </div>
          <div class="item">
            <SettingSwitch
              class="row"
              label="Show Collab badge"
              :on="settings.collab_badge"
              @set="(on) => save((s) => (s.collab_badge = on))"
            />
          </div>
          <SettingUpdate class="item" :ready="status?.update ?? null" />
        </section>

        <p v-if="status?.notice" class="meta notice">{{ status.notice }}</p>

        <section v-if="server !== 'off'">
          <h3>Stats</h3>
          <SettingSample
            :sample="settings.server.sample"
            @set="(sample) => save((s) => (s.server.sample = sample))"
          />
          <p v-if="serverText" class="meta">{{ serverText }}</p>
        </section>

        <details>
          <summary>Advanced</summary>
          <div class="item">
            <label class="row">
              <span>Shop scans per second</span>
              <span class="controls">
                <span class="read" :class="{ live: read.live }">{{ read.text }}</span>
                <input
                  class="box fps"
                  type="number"
                  min="8"
                  max="60"
                  :value="settings.shop_fps"
                  @change="save((s) => (s.shop_fps = Number(field($event).value)))"
                />
              </span>
            </label>
            <p v-if="status?.last_error" class="meta">
              Last error: {{ status.last_error.message }}
            </p>
          </div>
          <div class="item">
            <div class="row">
              <span>Stats server</span>
              <div class="segments" role="radiogroup" aria-label="Stats server">
                <button
                  v-for="[kind, label] in SERVERS"
                  :key="kind"
                  role="radio"
                  :aria-checked="server === kind"
                  :class="{ on: server === kind }"
                  @click="pickServer(kind)"
                >
                  {{ label }}
                </button>
              </div>
            </div>
            <input
              v-if="server === 'custom'"
              class="box address"
              :value="customUrl"
              placeholder="https://"
              aria-label="Stats server address"
              spellcheck="false"
              @change="nameServer(field($event).value)"
            />
          </div>
        </details>

        <section v-if="status?.stats_window_available">
          <h3>Developer</h3>
          <div class="item">
            <SettingSwitch
              class="row"
              label="Show debug panel"
              :on="settings.show_stats_window"
              @set="(on) => save((s) => (s.show_stats_window = on))"
            />
          </div>
          <div class="item">
            <SettingSwitch
              class="row"
              label="Read timer, gold, XP, streak and augments"
              :on="settings.read_extras"
              @set="(on) => save((s) => (s.read_extras = on))"
            />
          </div>
          <div class="item">
            <SettingSwitch
              class="row"
              label="Enable performance logging"
              :on="settings.log_performance"
              @set="(on) => save((s) => (s.log_performance = on))"
            />
          </div>
        </section>
      </template>
    </main>

    <p v-if="error" class="strip error">{{ error }}</p>
    <ul v-if="notesOpen && release" class="strip notes">
      <li v-for="note in release.notes" :key="note">{{ note }}</li>
    </ul>
    <footer>
      <span>TFT Buddy {{ status?.version }}</span>
      <button
        v-if="release?.notes.length"
        class="link"
        :aria-expanded="notesOpen"
        @click="notesOpen = !notesOpen"
      >
        What’s new
      </button>
      <button v-if="HAS_BACKEND" class="quit" @click="quit()">Exit TFT Buddy</button>
    </footer>
  </div>
</template>

<style scoped>
  .settings {
    display: flex;
    flex-direction: column;
    width: 420px;
    height: 100%;
    background: var(--panel);
    border-left: 1px solid var(--border);
    font-size: var(--fs-body);
    user-select: none;
  }
  /* The planner's own header continued: its bottom line and Close button sit where that one's do,
     inside the panel's frame. */
  header {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 57px;
    padding: 0 11px 3px 20px;
    border-bottom: 1px solid var(--border);
    background: linear-gradient(180deg, rgba(40, 49, 64, 0.7), rgba(26, 33, 44, 0.4));
  }
  header .tool {
    width: 40px;
    height: 40px;
  }
  header .tool svg {
    width: 22px;
    height: 22px;
  }
  h2 {
    margin: 0;
    color: var(--text);
    font-size: var(--fs-title);
  }
  main {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 20px 16px;
  }
  section,
  details {
    padding-top: 18px;
  }
  summary {
    width: fit-content;
    cursor: pointer;
  }
  h3,
  summary {
    margin: 0;
    color: var(--accent);
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  main :deep(.item) {
    padding: 2px 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.055);
  }
  main :deep(.item:last-child) {
    border-bottom: 0;
  }
  main :deep(.row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 44px;
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .meta {
    margin: 0;
    padding-bottom: 10px;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  section > .meta {
    padding-top: 9px;
  }
  .box {
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: var(--bg);
    color: var(--text);
    font-family: var(--mono);
    font-size: 13px;
  }
  .box:hover {
    border-color: var(--gold-dark);
  }
  .box:focus {
    outline: none;
    border-color: var(--accent);
  }
  /* The spinner would push the number off centre. */
  .fps {
    width: 52px;
    padding: 0;
    text-align: center;
    appearance: textfield;
  }
  .fps::-webkit-inner-spin-button {
    appearance: none;
  }
  .address {
    width: 100%;
    margin-bottom: 10px;
    user-select: text;
  }
  .read {
    display: flex;
    align-items: center;
    gap: 7px;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .read::before {
    content: '';
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--faint);
  }
  .read.live::before {
    background: var(--cost-2);
  }
  main :deep(.segments) {
    display: flex;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: var(--bg);
  }
  main :deep(.segments button) {
    height: 26px;
    padding: 0 11px;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: 13px;
  }
  main :deep(.segments button:hover) {
    color: var(--text);
  }
  main :deep(.segments .on) {
    background: #2a3442;
    color: var(--text);
  }
  .strip {
    flex: none;
    margin: 0;
    padding: 12px 20px;
    border-top: 1px solid var(--border);
    font-size: var(--fs-small);
  }
  .notes {
    max-height: 40%;
    overflow-y: auto;
    padding-left: 38px;
    line-height: 1.45;
  }
  .notice {
    color: var(--mid);
  }
  .error {
    color: var(--low);
  }
  footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 14px;
    height: 56px;
    padding: 0 20px;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 13px;
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
  }
  .link:hover {
    color: var(--gold-bright);
  }
  .quit {
    height: 32px;
    margin-left: auto;
    color: var(--text);
  }
  .quit:hover:not(:disabled) {
    border-color: var(--low);
    color: var(--low);
  }
</style>
