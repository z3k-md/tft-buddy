<script setup lang="ts">
  // Dev builds' stats window: what the game-state reader knows, in the game's bottom-right
  // corner until it's dragged by its header, whose minus collapses it to that header; clicks pass
  // through the rest. Rust shows, places and sizes it, and remembers both.
  // A value held while its spot is covered or off screen is dimmed; where something was read that
  // isn't trusted, that stands beside it in red (./known.ts). One never read is a dash. The player list has a row per place,
  // and the odds come from the level. Units lists the player's own, the board's then the bench's:
  // spot, champion and star, with ? for what isn't known. Under them, the trait list, the started
  // ones faint, and the augments, each with the round it came in.
  // The Collab line fills as the shop rules out groups and is full once the game's group is known.
  // App is what TFT Buddy itself uses, its WebView2 processes included: CPU as a share of the
  // whole machine, and memory.
  import { computed, onMounted, shallowRef } from 'vue';
  import { invoke } from '../perf';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { useSubscriptions } from '../lifecycle';
  import { COMMANDS, EVENTS, type CollabStatus } from '../planner/contract/types';
  import CollabLine from './CollabLine.vue';
  import { track, view, type Step } from './collab';
  import { seen, show } from './known';
  import { STATE_EVENT, type BoardRead, type Scene, type StatePayload } from './types';
  import { unitLines } from './units';

  const payload = shallowRef<StatePayload | null>(null);
  const collab = shallowRef<CollabStatus | null>(null);
  const trail = shallowRef<Step[]>([]);
  const keep = useSubscriptions();

  function noteCollab(status: CollabStatus | null) {
    collab.value = status;
    if (!status) return;
    const stage = s.value?.stage.value;
    trail.value = track(trail.value, status, stage ? `${stage.stage}-${stage.round}` : null);
  }

  onMounted(() => {
    keep(
      listen<StatePayload>(STATE_EVENT, (e) => {
        payload.value = e.payload;
      })
    );
    keep(listen<CollabStatus>(EVENTS.collab, (e) => noteCollab(e.payload)));
    void invoke<CollabStatus | null>(COMMANDS.collab).then(noteCollab);
  });

  const s = computed(() => payload.value?.state ?? null);
  const collapsed = computed(() => payload.value?.collapsed ?? false);
  const drag = () => void getCurrentWindow().startDragging();
  const collapse = () => void invoke('stats_collapse', { on: !collapsed.value });
  const collabView = computed(() => view(collab.value, trail.value));

  /** How many units stand in one place. */
  const count = (place: 'board' | 'bench') => (b: BoardRead) =>
    `${b.units.filter((u) => u.place === place).length}`;

  const SCENES: Record<Scene, string> = {
    off: 'No match',
    dimmed: 'Menu',
    unsure: 'Unclear',
    carousel: 'Carousel',
    fight: 'Fight',
    away: 'Scouting',
    home: 'Planning',
  };

  const rows = computed(() => {
    const p = payload.value;
    if (!p) return [];
    const { state: st, now_ms: now } = p;
    return [
      ['Scene', { text: SCENES[st.scene], dim: false, bad: '' }],
      ['Round', show(st.stage, now, (v) => `${v.stage}-${v.round}`)],
      ['Timer', show(st.timer, now, (v) => `${v}s`)],
      ['Level', show(st.level, now)],
      ['XP', show(st.xp, now, (v) => `${v.current} / ${v.needed}`)],
      ['Gold', show(st.gold, now)],
      ['Streak', show(st.streak, now)],
      ['Odds', { text: st.odds?.join(' · ') ?? '—', dim: !seen(st.level, now), bad: '' }],
      ['Board', show(st.board, now, count('board'))],
      ['Bench', show(st.board, now, count('bench'))],
    ] as const;
  });

  /** Whether the field's value is on screen now. */
  const onScreen = (field: 'shop' | 'board' | 'traits' | 'augments') => {
    const p = payload.value;
    return !!p && seen(p.state[field], p.now_ms);
  };
  /** Whether it's an older one, kept while its spot is covered. */
  const held = (field: 'board' | 'traits' | 'augments') => !!payload.value && !onScreen(field);
  const shopSeen = computed(() => onScreen('shop'));

  const units = computed(() => ({
    lines: unitLines(s.value?.board.value?.units ?? []),
    dim: held('board'),
  }));

  const traits = computed(() => {
    const list = s.value?.traits.value;
    return {
      rows: list?.rows ?? [],
      more: list?.more ? `+${list.more}` : '',
      dim: held('traits'),
    };
  });

  const augments = computed(() => ({
    list: (s.value?.augments.value ?? []).map((a) => ({
      // Several it could be: their plain version, as a guess.
      name: a.ids.length > 1 ? `${a.name}?` : (a.name ?? '?'),
      since: a.since ? `${a.since.stage}-${a.since.round}` : '',
    })),
    dim: held('augments'),
  }));

  const usage = computed(() => {
    const u = payload.value?.usage;
    return {
      cpu: u && u.cpu !== null ? `${u.cpu.toFixed(1)}%` : '—',
      memory: u ? `${Math.round(u.memory / 2 ** 20)} MB` : '—',
    };
  });

  /** Each place's player, dimmed when their row is held, with the HP a read that isn't trusted
   * saw instead. */
  const players = computed(() => {
    const p = payload.value;
    if (!p) return [];
    return p.state.players.map((k, i) => ({
      rank: i + 1,
      player: k.value,
      dim: !seen(k, p.now_ms),
      bad: show(k, p.now_ms, (v) => `${v.hp ?? ''}`).bad,
    }));
  });
</script>

<template>
  <header :class="{ collapsed }" @pointerdown.left="drag">
    <h2>Stats</h2>
    <button
      :title="collapsed ? 'Expand' : 'Collapse'"
      :aria-label="collapsed ? 'Expand' : 'Collapse'"
      @pointerdown.stop
      @click="collapse"
    >
      {{ collapsed ? '+' : '−' }}
    </button>
  </header>
  <div v-if="!collapsed" class="stats">
    <section>
      <h2>Game</h2>
      <dl>
        <template v-for="[label, f] in rows" :key="label">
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
      <ol v-if="s?.shop.value" class="list">
        <li
          v-for="(c, i) in s.shop.value"
          :key="i"
          :class="{ dim: !c.name, held: c.name && !shopSeen }"
        >
          {{ c.name ?? 'empty' }}
        </li>
      </ol>
      <p v-if="!shopSeen" class="dim">not on screen</p>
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
    <ol class="units" :class="{ held: units.dim }">
      <li v-for="(u, i) in units.lines" :key="i">
        <span class="spot dim">{{ u.spot }}</span>
        <span class="name" :class="{ dim: u.name === '?' }">{{ u.name }}</span>
        <span>{{ u.star }}</span>
      </li>
    </ol>
    <ul class="traits" :class="{ held: traits.dim }">
      <li v-for="t in traits.rows" :key="t.name ?? '?'" :class="{ dim: !t.active }">
        {{ t.name }} {{ t.count }}
      </li>
      <li v-if="traits.more" class="dim">{{ traits.more }}</li>
    </ul>
    <ul class="augments" :class="{ held: augments.dim }">
      <li v-for="(a, i) in augments.list" :key="i">
        {{ a.name }} <span class="dim">{{ a.since }}</span>
      </li>
    </ul>
    <CollabLine :view="collabView" />
  </div>
</template>

<style scoped>
  /* The part that takes clicks: its height is HEADER in src-tauri/src/windows/stats_window.rs. */
  header {
    position: absolute;
    inset: 0 0 auto;
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: 12px;
    border: 1px solid var(--gold-line);
    border-radius: var(--radius) var(--radius) 0 0;
    background: rgba(19, 25, 35, 0.95);
    cursor: move;
    user-select: none;
  }

  header.collapsed {
    border-radius: var(--radius);
  }

  header h2 {
    margin: 0;
  }

  header button {
    width: 28px;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-title);
    line-height: 1;
    cursor: pointer;
  }

  header button:hover {
    color: var(--gold-bright);
  }

  .stats {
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

  .bad {
    color: var(--low);
  }

  .dim {
    margin: 0;
    color: var(--faint);
  }
</style>
