<script setup lang="ts">
  // The shop marks switch in the panel's header, labelled as the game's own planner has its. The
  // floating button's right-click flips it too.
  import { shopMarks, toggleMarks } from '../status';

  const { on } = shopMarks;
</script>

<template>
  <button class="marks" role="switch" :aria-checked="on" :class="{ on }" @click="toggleMarks">
    <span>Highlights</span>
    <span class="track" aria-hidden="true"
      ><span class="knob"
        ><svg viewBox="0 0 20 20">
          <path v-if="on" class="glyph" d="M4.2 10.4l4.1 4.1L16 6" />
          <path v-else class="glyph" d="M4 4l12 12M16 4L4 16" /></svg></span
    ></span>
  </button>
</template>

<style scoped>
  .marks {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    height: var(--ctl-lg);
    margin-right: 6px;
    padding: 0 6px;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
  }
  .marks:hover {
    color: var(--text);
  }
  /* The game's own toggle, colour-picked from it: a pill with a gold rim between two dark
     hairlines, dark slate inside when off and hextech teal when on, and a round knob as tall as
     the pill (it overhangs the rim) in a gold ring, with a cream X or check. Rims are gradient
     borders (a padding-box fill over a border-box gradient). The knob is laid out in the track
     (flex, centred; it overflows the 26px content box by 3px a side), not placed by offsets, so
     it sits true at any zoom. */
  .track {
    flex: none;
    display: flex;
    align-items: center;
    width: 64px;
    height: 30px;
    border: 2px solid transparent;
    border-radius: 15px;
    background:
      linear-gradient(180deg, #091218, #1a1f24) padding-box,
      linear-gradient(180deg, #b09258, #8a6b32) border-box;
    box-shadow:
      0 0 0 1px #0e161b,
      inset 0 0 0 1px #0e161b,
      inset 0 3px 4px rgba(0, 0, 0, 0.45);
  }
  .knob {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    margin-left: -3px;
    border: 2.5px solid transparent;
    border-radius: 50%;
    background:
      radial-gradient(circle at 50% 40%, #232a30, #171d22) padding-box,
      linear-gradient(180deg, #ad8c4c, #8a6b32) border-box;
    box-shadow:
      0 0 0 1px #0e161b,
      inset 0 0 0 1px #0e161b,
      2px 0 3px rgba(0, 0, 0, 0.5);
    transition: transform 140ms ease;
  }
  .knob svg {
    width: 20px;
    height: 20px;
  }
  /* The glyph: a cream stroke with a dark hairline outline. */
  .glyph {
    fill: none;
    stroke: #cdbe91;
    stroke-width: 3.4;
    stroke-linecap: round;
    stroke-linejoin: round;
    filter: drop-shadow(0 0 0.6px #0e161b) drop-shadow(0 0 0.6px #0e161b);
  }
  .marks:hover .track,
  .marks:hover .knob {
    filter: brightness(1.12);
  }
  /* On: the rim lights to cream at the top, the track fills with teal (deeper at the top, under
     the inset shadow), and the knob turns slate-blue at the right end. It travels the content
     width (64 − 2·2) plus both 3px overhangs, less its own 32. */
  .marks.on {
    color: var(--text);
  }
  .marks.on .track {
    background:
      linear-gradient(180deg, #037a95, #0596aa 45%) padding-box,
      linear-gradient(180deg, #dccaa0, #c8a258 45%, #8c6c32) border-box;
  }
  .marks.on .knob {
    transform: translateX(34px);
    background:
      radial-gradient(circle at 50% 40%, #1f2c38, #18222b) padding-box,
      linear-gradient(180deg, #c8a258, #8c6c32) border-box;
    box-shadow:
      0 0 0 1px #0e161b,
      inset 0 0 0 1px #0e161b,
      -2px 0 4px rgba(4, 40, 48, 0.7);
  }
</style>
