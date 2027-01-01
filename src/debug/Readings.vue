<script setup lang="ts">
  // What the game-state reader knows, in the debug panel. A value held while its spot is covered
  // or off screen is dimmed; what was read there and isn't trusted stands beside it in red
  // (./known.ts).
  import { computed } from 'vue';
  import type { Augment, BoardRead, BoardUnit, Known, Scene, StatePayload } from '../contract';
  import CollabLine from './CollabLine.vue';
  import { round, type CollabView } from './collab';
  import { seen, show } from './known';
  import { benched, unitLines, type NameOf } from './units';

  const props = defineProps<{ payload: StatePayload; collab: CollabView; nameOf: NameOf }>();
  const state = computed(() => props.payload.state);
  const say = <T,>(field: Known<T>, fmt?: (value: T) => string) =>
    show(field, props.payload.now_ms, fmt);
  const onScreen = (field: Known<unknown>) => seen(field, props.payload.now_ms);

  const SCENES: Record<Scene, string> = {
    off: 'No match',
    dimmed: 'Menu',
    unsure: 'Unclear',
    carousel: 'Carousel',
    fight: 'Fight',
    away: 'Scouting',
    home: 'Planning',
  };

  const count = (units: (unit: BoardUnit) => boolean) => (board: BoardRead) =>
    `${board.units.filter(units).length}`;

  const fields = computed(() => {
    const { scene, stage, timer, level, xp, gold, streak, odds, board } = state.value;
    return [
      ['Scene', { text: SCENES[scene], dim: false, bad: '' }],
      ['Round', say(stage, round)],
      ['Timer', say(timer, (v) => `${v}s`)],
      ['Level', say(level)],
      ['XP', say(xp, (v) => `${v.current} / ${v.needed}`)],
      ['Gold', say(gold)],
      ['Streak', say(streak)],
      // Worked out from the level, so as good as it is.
      ['Odds', { text: odds?.join(' · ') ?? '—', dim: !onScreen(level), bad: '' }],
      [
        'Board',
        say(
          board,
          count((u) => !benched(u))
        ),
      ],
      ['Bench', say(board, count(benched))],
    ] as const;
  });

  /** Several it could be: their plain version, as a guess. */
  const augmentName = ({ ids, name }: Augment) => (ids.length > 1 ? `${name}?` : (name ?? '?'));

  /** What the app itself uses, its WebView2 processes included: CPU as a share of the machine. */
  const usage = computed(() => {
    const { cpu = null, memory = null } = props.payload.usage ?? {};
    return {
      cpu: cpu === null ? '—' : `${cpu.toFixed(1)}%`,
      memory: memory === null ? '—' : `${Math.round(memory / 2 ** 20)} MB`,
    };
  });

  /** Each place's player, with the HP a read that isn't trusted saw. */
  const players = computed(() =>
    state.value.players.map((row, i) => ({
      rank: i + 1,
      player: row.value,
      dim: !onScreen(row),
      bad: say(row, (v) => `${v.hp ?? ''}`).bad,
    }))
  );
</script>

<template>
  <div class="readings">
    <section>
      <h2>Game</h2>
      <dl>
        <template v-for="[label, f] in fields" :key="label">
          <dt>{{ label }}</dt>
          <dd>
            <span :class="{ held: f.dim }">{{ f.text }}</span>
            <span v-if="f.bad" class="bad">{{ f.bad }}</span>
          </dd>
        </template>
      </dl>
    </section>
    <section>
      <h2>Shop</h2>
      <ol v-if="state.shop.value" class="list">
        <li
          v-for="(c, i) in state.shop.value"
          :key="i"
          :class="{ dim: !c.name, held: c.name && !onScreen(state.shop) }"
        >
          {{ c.name ?? 'empty' }}
        </li>
      </ol>
      <p v-if="!onScreen(state.shop)" class="dim">not on screen</p>
      <div class="app">
        <h2>App</h2>
        <dl>
          <dt>CPU</dt>
          <dd>{{ usage.cpu }}</dd>
          <dt>Memory</dt>
          <dd>{{ usage.memory }}</dd>
        </dl>
      </div>
    </section>
    <section>
      <h2>Players</h2>
      <ol v-if="players.some((r) => r.player)" class="list">
        <li v-for="r in players" :key="r.rank" :class="{ you: r.player?.you, held: r.dim }">
          <span class="rank dim">{{ r.rank }}</span>
          <template v-if="r.player">
            <span class="name">{{ r.player.you ? 'You' : r.player.name || '?' }}</span>
            <span v-if="r.bad" class="bad">{{ r.bad }}</span>
            <span :class="{ bad: r.player.hp === null }">{{ r.player.hp ?? '?' }}</span>
          </template>
          <span v-else class="name dim">—</span>
        </li>
      </ol>
      <p v-else class="dim">not on screen</p>
    </section>
    <ol class="units" :class="{ held: !onScreen(state.board) }">
      <li v-for="(u, i) in unitLines(state.board.value?.units ?? [], nameOf)" :key="i">
        <span class="spot dim">{{ u.spot }}</span>
        <span class="name" :class="{ dim: u.name === '?' }">{{ u.name }}</span>
        <span>{{ u.star }}</span>
      </li>
    </ol>
    <ul class="traits" :class="{ held: !onScreen(state.traits) }">
      <li v-for="t in state.traits.value?.rows" :key="t.name ?? '?'" :class="{ dim: !t.active }">
        {{ t.name }} {{ t.count }}
      </li>
      <li v-if="state.traits.value?.more" class="dim">+{{ state.traits.value.more }}</li>
    </ul>
    <ul class="augments" :class="{ held: !onScreen(state.augments) }">
      <li v-for="(a, i) in state.augments.value" :key="i">
        {{ augmentName(a) }} <span class="dim">{{ a.since && round(a.since) }}</span>
      </li>
    </ul>
    <CollabLine :view="collab" />
  </div>
</template>

<style scoped>
  .readings {
    position: absolute;
    inset: 24px 0 0;
    display: grid;
    grid-template-columns: 1.05fr 1fr 1.25fr;
    grid-template-rows: 1fr auto auto auto auto;
    gap: 0 14px;
    padding: 10px 12px 8px;
    border: 1px solid var(--gold-line);
    border-top: 0;
    border-radius: 0 0 var(--radius) var(--radius);
    background: rgba(10, 14, 19, 0.9);
    color: var(--text);
    font-size: var(--fs-caption);
    font-variant-numeric: tabular-nums;
    user-select: none;
    overflow: hidden;
  }

  section {
    display: flex;
    flex-direction: column;
  }

  /* At the bottom of the shop's column, so it stays put as the shop changes. */
  .app {
    margin-top: auto;
    padding-bottom: 5px;
  }

  h2 {
    margin: 0 0 6px;
    color: var(--accent);
    font-size: var(--fs-micro);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 3px 10px;
    margin: 0;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .list li {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    overflow: hidden;
    white-space: nowrap;
  }

  /* Room for a full board and bench: five columns of four, filled downwards. */
  .units {
    grid-column: 1 / -1;
    display: grid;
    grid-template-rows: repeat(4, 15px);
    grid-auto-flow: column;
    grid-template-columns: repeat(5, 1fr);
    gap: 1px 12px;
    margin: 6px 0;
    padding: 0;
    list-style: none;
    font-size: var(--fs-micro);
    line-height: 15px;
  }

  .units li {
    display: flex;
    gap: 5px;
    min-width: 0;
    white-space: nowrap;
  }

  .units .spot {
    min-width: 2ch;
  }

  /* Room for nine traits, or five augments: two lines. */
  .traits,
  .augments {
    grid-column: 1 / -1;
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 1px 12px;
    height: 31px;
    margin: 0 0 6px;
    padding: 0;
    overflow: hidden;
    list-style: none;
    font-size: var(--fs-micro);
    line-height: 15px;
  }

  .rank {
    min-width: 1ch;
    text-align: right;
  }

  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .you {
    color: var(--gold-bright);
  }

  .held {
    opacity: 0.5;
  }

  .dim {
    margin: 0;
    color: var(--faint);
  }
</style>
