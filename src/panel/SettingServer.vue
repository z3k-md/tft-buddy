<script setup lang="ts">
  // The catalog server in Settings: TFT Buddy's own (saved as an empty address), another, or none.
  import { computed } from 'vue';
  import { SERVER_OFF } from '../contract';
  import SettingChoice from './SettingChoice.vue';

  type Server = 'own' | 'custom' | 'off';
  const SERVERS: [Server, string][] = [
    ['own', 'TFT Buddy'],
    ['custom', 'Custom'],
    ['off', 'Off'],
  ];

  const props = defineProps<{ url: string; save: (url: string) => Promise<void> }>();
  /** Custom is picked, but no address typed yet: nothing is saved until there is one. */
  const naming = defineModel<boolean>('naming', { required: true });

  const server = computed<Server>(() => {
    if (naming.value) return 'custom';
    return !props.url ? 'own' : props.url === SERVER_OFF ? 'off' : 'custom';
  });
  function pick(next: Server) {
    naming.value = next === 'custom';
    if (next !== 'custom') void props.save(next === 'off' ? SERVER_OFF : '');
  }
  async function name(e: Event) {
    await props.save((e.target as HTMLInputElement).value);
    naming.value = false;
  }
</script>

<template>
  <div class="item">
    <div class="row">
      <span>Stats server</span>
      <SettingChoice aria-label="Stats server" :options="SERVERS" :picked="server" @pick="pick" />
    </div>
    <input
      v-if="server === 'custom'"
      class="box address"
      :value="url === SERVER_OFF ? '' : url"
      placeholder="https://"
      aria-label="Stats server address"
      spellcheck="false"
      @change="name"
    />
  </div>
</template>

<style scoped src="./setting.css"></style>
<style scoped>
  .address {
    width: 100%;
    margin-bottom: 10px;
    user-select: text;
  }
</style>
