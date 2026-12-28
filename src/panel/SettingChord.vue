<script setup lang="ts">
  // One of the planner's chords in Settings: a click on it takes the next combo pressed (a modifier
  // and a key), Esc cancels. Rust releases the chords meanwhile, so their keys reach this page.
  import { onBeforeUnmount, ref } from 'vue';
  import { setChordRecording } from '../api';
  import { chordLabel, chordRecording, modifierNames, readChord } from '../chord';
  import Glyph from '../planner/Glyph.vue';

  const props = defineProps<{
    label: string;
    /** As set ("Ctrl+H"); empty when it's off. */
    chord: string;
    /** Why it doesn't work, while that lasts. */
    problem: string | null;
    /** Sets it. Returns why it was refused, or ''. */
    save: (chord: string) => Promise<string>;
  }>();

  /** This one is being recorded; `chordRecording` is true while any is. */
  const recording = ref(false);
  const hint = ref('');
  const error = ref('');
  onBeforeUnmount(stop);

  async function set(chord: string) {
    stop();
    error.value = await props.save(chord);
  }

  function onKey(e: KeyboardEvent) {
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.repeat) return;
    const got = readChord(e);
    if (got.kind === 'cancel') stop();
    else if (got.kind === 'hint') hint.value = got.hint;
    else if (got.kind === 'chord') void set(got.chord);
  }

  function record() {
    recording.value = chordRecording.value = true;
    hint.value = error.value = '';
    // The button lets go of the keyboard, so a key pressed now can't press it again.
    (document.activeElement as HTMLElement | null)?.blur();
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('blur', stop);
    setChordRecording(true).catch(() => undefined);
  }

  function stop() {
    if (!recording.value) return;
    recording.value = chordRecording.value = false;
    window.removeEventListener('keydown', onKey, true);
    window.removeEventListener('blur', stop);
    setChordRecording(false).catch(() => undefined);
  }
</script>

<template>
  <div>
    <div class="row">
      <span>{{ label }}</span>
      <div class="controls">
        <button
          class="chord"
          :class="{ recording }"
          :disabled="chordRecording && !recording"
          :title="recording ? 'Cancel (Esc)' : 'Click, then press the new shortcut'"
          @click="recording ? stop() : record()"
        >
          {{ recording ? 'Press keys…' : chord ? chordLabel(chord) : 'Off' }}
        </button>
        <button
          v-if="chord && !recording"
          class="clear"
          title="Turn the shortcut off"
          aria-label="Turn the shortcut off"
          @click="set('')"
        >
          <Glyph name="close" />
        </button>
      </div>
    </div>
    <p v-if="recording" class="meta">
      {{ hint || `Hold ${modifierNames()} and press a key. Esc cancels.` }}
    </p>
    <p v-else-if="error || problem" class="meta error">{{ error || problem }}</p>
  </div>
</template>

<style scoped>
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
  .chord {
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: var(--bg);
    color: var(--text);
    font-family: var(--mono);
    font-size: 13px;
  }
  .chord:hover:not(:disabled) {
    border-color: var(--gold-dark);
  }
  .chord:focus {
    outline: none;
    border-color: var(--accent);
  }
  .chord.recording {
    border-color: var(--accent);
    color: var(--accent);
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
  .meta {
    margin: 0;
    padding-bottom: 10px;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .error {
    color: var(--low);
  }
</style>
