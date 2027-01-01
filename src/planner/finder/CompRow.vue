<script setup lang="ts">
  // A comp in a list: what leads it (its number or its star), its name and its champions. Those
  // searched for are ringed, those on the player's board underlined.
  import type { CatalogIndex } from '../catalog';
  import Face from '../parts/Face.vue';
  import { tips } from '../tips/tips';

  defineProps<{
    index: CatalogIndex;
    name: string;
    unitIds: readonly string[];
    searched: ReadonlySet<string>;
    inPlan: ReadonlyMap<string, number>;
    note: string;
    /** The note in full. */
    says?: string;
  }>();
  const emit = defineEmits<{ open: [] }>();
</script>

<template>
  <div class="comp" role="button" @click="emit('open')">
    <span class="lead"><slot /></span>
    <span class="name">{{ name }}</span>
    <span class="end"
      ><span class="note" v-on="tips.label(says)">{{ note }}</span
      ><slot name="end"
    /></span>
    <span class="faces">
      <Face
        v-for="id in unitIds"
        :id="id"
        :key="id"
        :index="index"
        :carry="searched.has(id)"
        :class="{ mine: inPlan.has(id) }"
      />
    </span>
  </div>
</template>

<style scoped>
  .comp {
    display: grid;
    grid-template-columns: 54px minmax(0, 1fr) auto;
    align-items: center;
    gap: 3px 9px;
    padding: 7px 8px 9px 4px;
    border: 1px solid transparent;
    border-bottom-color: var(--line);
    cursor: pointer;
  }
  .comp:hover {
    background: var(--hover);
  }
  .comp[aria-current='true'] {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .lead {
    grid-row: 1 / 3;
    display: grid;
    place-items: center;
    font-size: 19px;
  }
  .name {
    overflow: hidden;
    font-size: var(--fs-small);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .end {
    display: flex;
    align-items: center;
    height: 20px;
    color: var(--muted);
    font-size: var(--fs-caption);
    white-space: nowrap;
  }
  /* What acts on the row stands where its note does, and comes with the pointer. */
  .end:has(button) > :last-child {
    display: none;
  }
  .comp:hover .end:has(button) > .note {
    display: none;
  }
  .comp:hover .end > :last-child {
    display: block;
  }
  .faces {
    grid-column: 2 / 4;
    display: flex;
    gap: 3px;
  }
  .mine {
    position: relative;
    box-shadow: 0 3px 0 -1px var(--picked);
  }
  .carry.mine {
    box-shadow:
      0 0 0 1.5px var(--gold-bright),
      0 4px 0 0 var(--picked);
  }
</style>
