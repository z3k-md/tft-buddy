<script setup lang="ts">
  // Settings, opened from the planner panel: a header and footer that stay put, and one line per
  // setting between them. The panel, which outlives it, passes in what's live.
  import { computed, onMounted, ref } from 'vue';
  import { invoke } from '../ipc';
  import { MAX_FPS, MIN_FPS, SERVER_OFF, type StatsOverview, type Status } from '../contract';
  import { MAC } from '../platform';
  import { tips } from '../planner/tips/tips';
  import Glyph from '../ui/Glyph.vue';
  import { useNow } from '../ui/ago';
  import changelog from '../../CHANGELOG.md?raw';
  import { newest } from './changelog';
  import SettingChord from './SettingChord.vue';
  import SettingSample from './SettingSample.vue';
  import SettingServer from './SettingServer.vue';
  import SettingSwitch from './SettingSwitch.vue';
  import SettingUpdate from './SettingUpdate.vue';
  import type { HeldSettings, Patch } from './settings';
  import { readText, statsText } from './settingsText';

  const props = defineProps<{
    held: HeldSettings;
    /** The app's status, once a second; null until the first. */
    status: Status | null;
    /** How the stats pack from the same server stands (src-tauri/src/data/stats/mod.rs). */
    stats: StatsOverview | null;
  }>();
  defineEmits<{ close: [] }>();

  const release = newest(changelog);
  const notesOpen = ref(false);

  const { settings, load, change, changeSample } = props.held;
  const error = ref('');
  /** Another server is being named. */
  const naming = ref(false);

  const clock = useNow();
  const serverText = computed(() => statsText(props.stats, clock.value));
  const read = computed(() => readText(props.status));

  const dialog = ref<HTMLElement | null>(null);
  onMounted(async () => {
    // It's still off the panel's edge, about to slide in: scrolled to, it would jump there first.
    dialog.value?.focus({ preventScroll: true });
    error.value = await load();
  });

  async function save(patch: Patch) {
    error.value = await change(patch);
  }
  function saveScans(e: Event) {
    const box = e.target as HTMLInputElement;
    if (box.value) void save({ shop_fps: Number(box.value) });
    // Emptied, or no number.
    else box.value = `${settings.value?.shop_fps}`;
  }
</script>

<template>
  <div ref="dialog" class="settings" role="dialog" tabindex="-1" aria-label="Settings">
    <header>
      <h2>Settings</h2>
      <button
        class="tool"
        aria-label="Close settings"
        v-on="tips.label('Close (Esc)')"
        @click="$emit('close')"
      >
        <Glyph name="close" />
      </button>
    </header>

    <main>
      <template v-if="settings">
        <section>
          <h3>General</h3>
          <SettingChord
            label="Planner shortcut"
            :chord="settings.hotkey"
            :problem="status?.hotkey.problem ?? null"
            :save="(chord) => change({ hotkey: chord })"
          />
          <SettingChord
            label="Snapshot shortcut"
            :chord="settings.board_hotkey"
            :problem="status?.board_hotkey.problem ?? null"
            :save="(chord) => change({ board_hotkey: chord })"
          />
          <SettingSwitch
            :label="MAC ? 'Open at login' : 'Start with Windows'"
            :on="settings.start_with_windows ?? true"
            @set="(on) => save({ start_with_windows: on })"
          />
          <SettingSwitch
            label="Show planning strip"
            :on="settings.plan_strip"
            @set="(on) => save({ plan_strip: on })"
          />
          <SettingSwitch
            label="Show Collab badge"
            :on="settings.collab_badge"
            @set="(on) => save({ collab_badge: on })"
          />
          <SettingUpdate :ready="status?.update ?? null" />
        </section>

        <p v-if="status?.notice" class="meta notice">{{ status.notice }}</p>

        <section v-if="naming || settings.server.server_url !== SERVER_OFF">
          <h3>Stats</h3>
          <SettingSample
            :sample="settings.server.sample"
            @change="async (edit) => (error = await changeSample(edit))"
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
                  :min="MIN_FPS"
                  :max="MAX_FPS"
                  :value="settings.shop_fps"
                  @change="saveScans"
                />
              </span>
            </label>
            <p v-if="status?.last_error" class="meta">
              Last error: {{ status.last_error.message }}
            </p>
          </div>
          <SettingServer
            v-model:naming="naming"
            :url="settings.server.server_url"
            :save="(server_url) => save({ server: { server_url } })"
          />
        </details>

        <section v-if="status?.debug_panel_available">
          <h3>Developer</h3>
          <SettingSwitch
            label="Show debug panel"
            :on="settings.show_stats_window"
            @set="(on) => save({ show_stats_window: on })"
          />
          <SettingSwitch
            label="Read timer, gold, XP, streak and augments"
            :on="settings.read_extras"
            @set="(on) => save({ read_extras: on })"
          />
          <SettingSwitch
            label="Enable performance logging"
            :on="settings.log_performance"
            @set="(on) => save({ log_performance: on })"
          />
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
      <button class="quit" @click="invoke('quit')">Exit TFT Buddy</button>
    </footer>
  </div>
</template>

<style scoped src="./setting.css"></style>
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
  section > .meta {
    padding-top: 9px;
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
    background: var(--good);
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
    color: var(--warn);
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
    border-color: var(--bad);
    color: var(--bad);
  }
</style>
