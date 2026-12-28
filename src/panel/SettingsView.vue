<script setup lang="ts">
  // Settings, opened from the planner panel: a header and footer that stay put, and one line per
  // setting between them. The panel, which outlives it, passes in what's live.
  import { computed, onBeforeUnmount, onMounted, ref, toRaw, type Ref } from 'vue';
  import {
    getSettings,
    HAS_BACKEND,
    quit,
    setChordRecording,
    setSettings,
    type Settings,
    type Status,
  } from '../api';
  import { chordLabel, chordRecording, modifierNames, readChord } from '../chord';
  import { errorText } from '../errors';
  import { MAC } from '../platform';
  import Glyph from '../planner/Glyph.vue';
  import { ago, statsLine, useNow } from '../planner/stats';
  import type { StatsOverview } from '../planner/types';
  import changelog from '../../CHANGELOG.md?raw';
  import { newest } from './changelog';
  import SettingSwitch from './SettingSwitch.vue';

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
  const statsText = computed(() => {
    const o = props.stats;
    if (!o || o.status.kind === 'off') return null;
    const now = clock.value;
    const kept = o.pack ? `; showing the stats from ${ago(o.fetched_ms ?? now, now)}` : '';
    switch (o.status.kind) {
      case 'loading':
        return o.pack ? `${statsLine(o.pack, o.fetched_ms, now)} · checking for newer` : 'Loading…';
      case 'ready':
        return o.pack ? statsLine(o.pack, o.fetched_ms, now) : null;
      case 'error':
        return `Couldn't refresh (${o.status.message})${kept}`;
      case 'other_set':
        return `The server only has stats for Set ${o.status.set}`;
    }
  });

  onMounted(async () => {
    if (!HAS_BACKEND) return;
    try {
      settings.value = await getSettings();
    } catch (e) {
      error.value = errorText(e, JSON.stringify);
    }
  });
  onBeforeUnmount(stopRecording);

  /** Saves a change; a refusal shows in `where` (the page's error line unless said). */
  async function save(change: (s: Settings) => void, where: Ref<string> = error) {
    if (!settings.value) return;
    const next = structuredClone(toRaw(settings.value));
    change(next);
    try {
      settings.value = await setSettings(next);
      error.value = '';
      chordError.value = '';
    } catch (e) {
      where.value = errorText(e, JSON.stringify);
      // Put the refused control (a switch, the chord) back as it was.
      settings.value = { ...settings.value };
    }
  }

  // The planner chord: a click on it takes the next combo pressed (a modifier and a key), Esc cancels.
  // Rust releases the old chord meanwhile, so its keys reach this page.
  const chordError = ref('');
  const chordHint = ref('');

  function onRecordKey(e: KeyboardEvent) {
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.repeat) return;
    const got = readChord(e);
    if (got.kind === 'cancel') stopRecording();
    else if (got.kind === 'hint') chordHint.value = got.hint;
    else if (got.kind === 'chord') {
      stopRecording();
      void save((s) => (s.hotkey = got.chord), chordError);
    }
  }

  function startRecording() {
    if (chordRecording.value) return;
    chordRecording.value = true;
    chordHint.value = '';
    // The chord button lets go of the keyboard, so a key pressed now can't press it again.
    (document.activeElement as HTMLElement | null)?.blur();
    chordError.value = '';
    window.addEventListener('keydown', onRecordKey, true);
    window.addEventListener('blur', stopRecording);
    setChordRecording(true).catch(() => undefined);
  }

  function stopRecording() {
    if (!chordRecording.value) return;
    chordRecording.value = false;
    chordHint.value = '';
    window.removeEventListener('keydown', onRecordKey, true);
    window.removeEventListener('blur', stopRecording);
    setChordRecording(false).catch(() => undefined);
  }

  function chordOff() {
    stopRecording();
    void save((s) => (s.hotkey = ''), chordError);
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

  /** How the shop read is going, and whether shops are being read. */
  const read = computed(() => {
    const s = props.status;
    if (!s) return { live: false, text: 'Starting…' };
    if (!s.game) return { live: false, text: 'TFT isn’t open' };
    if (!s.capturing) return { live: false, text: 'Starting capture…' };
    const ms = s.read_ms == null ? '' : ` · ${s.read_ms.toFixed(0)} ms`;
    return { live: true, text: `${s.read_fps.toFixed(1)}/s${ms}` };
  });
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
          <div class="item">
            <div class="row">
              <span>Planner shortcut</span>
              <div class="controls">
                <button
                  class="box chord"
                  :class="{ recording: chordRecording }"
                  :title="chordRecording ? 'Cancel (Esc)' : 'Click, then press the new shortcut'"
                  @click="chordRecording ? stopRecording() : startRecording()"
                >
                  {{
                    chordRecording
                      ? 'Press keys…'
                      : settings.hotkey
                        ? chordLabel(settings.hotkey)
                        : 'Off'
                  }}
                </button>
                <button
                  v-if="settings.hotkey && !chordRecording"
                  class="clear"
                  title="Turn the shortcut off"
                  aria-label="Turn the shortcut off"
                  @click="chordOff"
                >
                  <Glyph name="close" />
                </button>
              </div>
            </div>
            <p v-if="chordRecording" class="meta">
              {{ chordHint || `Hold ${modifierNames()} and press a key. Esc cancels.` }}
            </p>
            <p v-else-if="chordError" class="meta error">{{ chordError }}</p>
            <p v-else-if="status?.hotkey_problem" class="meta error">{{ status.hotkey_problem }}</p>
          </div>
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
        </section>

        <p v-if="status?.notice" class="meta notice">{{ status.notice }}</p>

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
            <p v-if="statsText" class="meta">{{ statsText }}</p>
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
              label="Enable performance logging"
              :on="settings.log_performance"
              @set="(on) => save((s) => (s.log_performance = on))"
            />
          </div>
        </section>
      </template>
    </main>

    <p v-if="error" class="strip error">{{ error }}</p>
    <p v-if="status?.update" class="strip notice">
      Version {{ status.update }} installs itself once TFT and this planner are closed.
    </p>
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
  .item {
    padding: 2px 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.055);
  }
  .item:last-child {
    border-bottom: 0;
  }
  .row {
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
  .chord.recording {
    border-color: var(--accent);
    color: var(--accent);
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
  .clear {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    margin-right: -5px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
  }
  .clear:hover {
    color: var(--text);
  }
  .clear svg {
    width: 13px;
    height: 13px;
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
  .segments {
    display: flex;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: var(--bg);
  }
  .segments button {
    height: 26px;
    padding: 0 11px;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: 13px;
  }
  .segments button:hover {
    color: var(--text);
  }
  .segments .on {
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
