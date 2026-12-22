<script setup lang="ts">
// 边打边出，认用户的口语
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import options from 'virtual:options';
import { FN, GUNS, MORE, groupOf, type FnId, type PageId, type SetTab } from './catalog';
import { ASKS } from './help';
import { go, ui, type Seek } from './store';
interface Hit { name: string; say: string; words: string; go?: PageId; tab?: SetTab; help?: string; seek?: Seek }
const ALL: Hit[] = [...(Object.keys(FN) as FnId[]).map(k => ({ ...FN[k], go: k as PageId })), ...MORE, ...ASKS.map(a => ({ name: a.name, say: '帮你找原因', words: a.words, help: a.id })), { name: '帮我查问题', say: '说一下哪里不对，软件帮你找原因', words: '没反应 没用 坏了 失灵 出问题 不工作 帮助 客服', help: '' }];
const at = (page: string) => (page === 'set' ? '设置' : FN[page as FnId].name);
/** 具体的选项和枪：排在功能后面，点了直接跳到那一行 */
const FINE: Hit[] = [
  ...options.filter(o => !MORE.some(m => m.name === o.name)).map(o => ({ name: o.name, say: `在「${at(o.page)}」里`, words: o.say ?? '', go: o.page as PageId, tab: o.tab as SetTab | undefined, seek: { name: o.name, more: o.more } })),
  ...GUNS.flatMap(([, l]) => l).flatMap(g => (['gun', 'kill'] as const).filter(k => k === 'kill' || !/knife|grenade|molotov/.test(g.id)).map(k => ({ name: `${g.name} 的${k === 'gun' ? '枪声' : '击杀音效'}`, say: '单独给这把枪换', words: g.id, go: k, seek: { name: '想给某把枪单独换？', gun: g.id } }))),
];
const q = ref(''), open = ref(false), i = ref(0), box = ref<HTMLElement>(), input = ref<HTMLInputElement>();
function score(e: Hit, t: string) {
  const n = e.name.toLowerCase(), all = `${n} ${e.say} ${e.words}`.toLowerCase();
  if (n === t) return 12;
  if (n.includes(t) || n.replace(/[-\s]/g, '').includes(t.replace(/[-\s]/g, ''))) return 9;
  if (all.includes(t)) return 6;
  const u = [...new Set(t)], c = u.length > 1 && /^[\u4e00-\u9fff]+$/.test(t) ? u.filter(x => all.includes(x)).length / u.length : 0;
  return c >= 0.6 ? c * 4 : 0;
}
const hits = computed(() => {
  const t = q.value.trim().toLowerCase();
  if (!t) return ['准心', '总音量', '没声音', '快捷键', '备份和恢复'].map(n => ALL.find(e => e.name === n)!);
  return [...ALL.map(e => [score(e, t) * 1.2, e] as const), ...FINE.map(e => [score(e, t), e] as const)].filter(([k]) => k).sort((a, b) => b[0] - a[0]).slice(0, 6).map(([, e]) => e);
});
function pick(e?: Hit) {
  if (!e) return;
  close();
  input.value?.blur();
  if (e.help !== undefined) ui.help = e.help;
  else go(e.go!, e.tab, e.seek);
}
const close = () => { q.value = ''; open.value = false; i.value = 0; };
function key(e: KeyboardEvent) {
  if (e.key === 'Enter') pick(hits.value[i.value]);
  else if (e.key === 'Escape') { close(); input.value?.blur(); }
  else if (/^Arrow(Up|Down)$/.test(e.key)) { e.preventDefault(); const n = hits.value.length || 1; i.value = (i.value + (e.key === 'ArrowDown' ? 1 : n - 1)) % n; }
}
const slash = (e: KeyboardEvent) => { if (e.key === '/' && !(e.target as HTMLElement).matches('input,select') && ui.page !== 'guide') { e.preventDefault(); input.value?.focus(); } };
const away = (e: Event) => { if (!box.value?.contains(e.target as Node)) close(); };
onMounted(() => { addEventListener('keydown', slash); addEventListener('pointerdown', away); addEventListener('focusin', away); });
onBeforeUnmount(() => { removeEventListener('keydown', slash); removeEventListener('pointerdown', away); removeEventListener('focusin', away); });
</script>
<template>
  <div ref="box" class="search">
    <input id="find" ref="input" v-model="q" class="find" type="text" role="combobox" :aria-expanded="open" aria-controls="hits" :aria-activedescendant="open && hits.length ? 'hit' + i : undefined" autocomplete="off" placeholder="搜功能或问题" title="按 / 也能开始搜" aria-label="搜索功能或问题" @focus="open = true" @input="open = true; i = 0" @keydown="key" />
    <div v-if="open" id="hits" role="listbox"><button v-for="(e, k) in hits" :id="'hit' + k" :key="e.name + e.say" role="option" tabindex="-1" :aria-selected="k === i" @click="pick(e)"><b>{{ e.name }}</b><small>{{ e.help !== undefined ? '查问题' : e.go === 'lib' ? '素材库' : groupOf(e.go!) }}</small><small>{{ e.say }}</small></button><p v-if="!hits.length">没找到。换个说法，比如「准心」「没声音」</p></div>
  </div>
</template>
