<script setup lang="ts">
// 选枪。单选为主，要一次选多把再打开多选；按住 Ctrl 也行
import { computed, ref } from 'vue';
import { GUNS, type GunDef } from '../catalog';
const sel = defineModel<string[]>({ required: true });
const p = withDefaults(defineProps<{ title: string; skip?: string[]; extra?: GunDef[]; all?: boolean; tag?: (id: string) => string; always?: boolean }>(), { skip: () => [], extra: () => [], tag: () => '' });
const multi = ref(false);
const kinds = computed(() => GUNS.map(([k, l], i) => [k, [...l.filter(g => !p.skip.includes(g.id)), ...(i === GUNS.length - 1 ? p.extra : [])]] as const).filter(([, l]) => l.length));
function hit(id: string, e: MouseEvent) {
  sel.value = p.always || multi.value || e.ctrlKey ? (sel.value.includes(id) ? sel.value.filter(x => x !== id) : [...sel.value, id]) : [id];
}
function kind(l: readonly { id: string }[]) {
  const ids = l.map(g => g.id), full = ids.every(x => sel.value.includes(x));
  sel.value = p.always ? (full ? sel.value.filter(x => !ids.includes(x)) : [...new Set([...sel.value, ...ids])]) : ids;
}
</script>
<template>
  <div class="bar sp"><h2>{{ title }}</h2><div class="bar"><button v-if="!always" class="btn" :aria-pressed="multi" @click="multi = !multi">{{ multi ? '多选中，点完再按一下' : '一次选多把' }}</button><slot /></div></div>
  <div v-if="all" class="kind"><span>全部</span><div><button class="gun" :aria-pressed="!sel.length" @click="sel = []">所有枪</button></div></div>
  <div v-for="[k, l] in kinds" :key="k" class="kind"><button :title="`选中全部${k}`" @click="kind(l)">{{ k }}</button><div><button v-for="g in l" :key="g.id" class="gun" :aria-pressed="sel.includes(g.id)" @click="hit(g.id, $event)">{{ g.name }}<small v-if="tag(g.id)">{{ tag(g.id) }}</small></button></div></div>
</template>
