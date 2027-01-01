<script setup lang="ts">
  // This game's Collab champions, at the top of the Traits tab. While the game hasn't settled the
  // group, it says how many of the set's are still possible, and once those are few, shows their
  // champions: solid when every group left has them, dimmed when only some do. A group picked
  // overrides what the game shows for this match, and "Drop pick" goes back to that.
  import { computed, ref } from 'vue';
  import Face from '../parts/Face.vue';
  import TraitIcon from '../../ui/TraitIcon.vue';
  import { collabFaces } from '../collab';
  import CollabPicker from './CollabPicker.vue';
  import type { CatalogIndex } from '../catalog';
  import type { CollabStatus } from '../../contract';
  import { tips } from '../tips/tips';

  const props = defineProps<{
    status: CollabStatus;
    index: CatalogIndex;
  }>();
  const emit = defineEmits<{
    /** A group for this game, or null to go back to what the game shows. */
    pick: [group: number | null];
  }>();

  const open = ref(false);

  const trait = computed(() => props.index.trait(props.status.trait_id));
  const known = computed(() => props.status.group !== null);
  const faces = computed(() => collabFaces(props.status));

  /** At most three names, then "+n". */
  function few(ids: readonly string[]): string {
    const names = ids.slice(0, 3).map((id) => props.index.nameOf(id));
    return names.join(', ') + (ids.length > 3 ? ` +${ids.length - 3}` : '');
  }

  function choose(i: number | null) {
    emit('pick', i);
    open.value = false;
  }
</script>

<template>
  <div class="collab" :class="{ known }">
    <div class="head">
      <span class="hex">
        <TraitIcon v-if="trait" :id="trait.id" :icon="trait.icon" />
      </span>
      <span class="body">
        <span class="title">
          {{ trait?.name ?? 'Collab' }}
          <span v-if="status.picked !== null" class="src">your pick</span>
          <span v-else-if="known" class="src">from the game</span>
          <span v-else class="src">
            {{ status.left.length }} of {{ status.groups.length }} groups left
          </span>
        </span>
        <span v-if="!known && (status.seen.length || status.ruled_out.length)" class="units">
          <template v-if="status.seen.length">with {{ few(status.seen) }}</template>
          <template v-if="status.seen.length && status.ruled_out.length"> · </template>
          <template v-if="status.ruled_out.length">not {{ few(status.ruled_out) }}</template>
        </span>
        <span v-else-if="!known" class="units">Hover it in the game’s trait list</span>
      </span>
      <span class="end">
        <button
          v-if="status.picked !== null"
          class="btn"
          v-on="tips.label('Go by what the game shows')"
          @click="choose(null)"
        >
          Drop pick
        </button>
        <button class="btn" :aria-expanded="open" @click="open = !open">
          {{ open ? 'Close' : known ? 'Change' : 'Pick' }}
        </button>
      </span>
    </div>

    <div v-if="faces && !open" class="faces">
      <Face v-for="id in faces.sure" :id="id" :key="id" :index="index" />
      <Face v-for="id in faces.maybe" :id="id" :key="id" class="maybe" :index="index" />
    </div>

    <CollabPicker
      v-if="open"
      :status="status"
      :index="index"
      @pick="choose"
      @close="open = false"
    />
  </div>
</template>

<style scoped>
  .collab {
    margin: 0 0 8px;
    padding: 6px 8px 6px 6px;
    border: 1px solid var(--line, rgba(255, 255, 255, 0.07));
    border-radius: 2px;
    background: rgba(196, 181, 253, 0.04);
  }

  .collab.known {
    border-color: rgba(196, 181, 253, 0.28);
  }

  .head {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 8px;
  }

  .hex {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 27px;
    clip-path: var(--hex-clip);
    background: #222a35;
  }

  .known .hex {
    background: var(--lobby);
  }

  .hex img {
    width: 16px;
    height: 16px;
    object-fit: contain;
    opacity: 0.6;
  }

  .known .hex img {
    filter: brightness(0);
    opacity: 0.82;
  }

  .body {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 1px;
    line-height: 1.2;
  }

  .title {
    display: flex;
    align-items: baseline;
    gap: 6px;
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
  }

  .src {
    color: var(--lobby);
    font-size: var(--fs-caption);
    font-weight: 600;
  }

  .units {
    font-size: var(--fs-caption);
    color: var(--faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .faces {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-top: 7px;
  }

  .faces .maybe {
    border-style: dashed;
    opacity: 0.45;
  }

  .faces .maybe:hover {
    opacity: 1;
  }

  .end {
    display: flex;
    gap: 4px;
  }

  .btn {
    height: 22px;
    padding: 0 8px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 2px;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 700;
    white-space: nowrap;
    cursor: pointer;
  }

  .btn:hover {
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
