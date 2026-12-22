<script setup lang="ts">
// 从装好的声音里挑一个，旁边能试听
import { computed } from 'vue';
import type { Preview } from '../gen/Preview';
import { play } from '../sound';
const v = defineModel<string | null>({ required: true });
const p = defineProps<{ label: string; names: string[]; preview: (style: string) => Preview; none?: string }>();
const gone = computed(() => v.value && !p.names.includes(v.value));
function set(e: Event) { v.value = (e.target as HTMLSelectElement).value || null; if (v.value) play(p.preview(v.value)); }
</script>
<template>
  <span class="pick"><select :value="v ?? ''" :aria-label="label" @change="set"><option value="">{{ none ?? '不出声' }}</option><option v-if="gone" :value="v">{{ v }}（素材不见了）</option><option v-for="n in names" :key="n" :value="n">{{ n }}</option></select><button class="play" :disabled="!v" :aria-label="`试听${label}`" @click="v && play(preview(v))"><svg viewBox="0 0 12 14" aria-hidden="true"><path d="M1 0l11 7-11 7z" /></svg></button></span>
</template>
