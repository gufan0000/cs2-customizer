<script setup lang="ts">
import { computed, nextTick, onErrorCaptured, onMounted, ref, watch, watchEffect } from 'vue';
import type { FnId } from './catalog';
import { DIR } from './catalog';
import { msg, s, start, ui, undo } from './store';
import { EFFECTS, css } from './fx';
import { effectAt, kill, stage, stopShow, visible } from './stage';
import { inApp } from './core';
import { hush } from './sound';
import { box, take } from './take';
import Stage from './Stage.vue';
import Top from './Top.vue';
import Dir from './Dir.vue';
import Help from './Help.vue';
import Home from './pages/Home.vue';
import Guide from './pages/Guide.vue';
import Styles from './pages/Styles.vue';
import Swap from './pages/Swap.vue';
import Cues from './pages/Cues.vue';
import Effects from './pages/Effects.vue';
import Icon from './pages/Icon.vue';
import Crosshair from './pages/Crosshair.vue';
import Flash from './pages/Flash.vue';
import Hud from './pages/Hud.vue';
import Magnifier from './pages/Magnifier.vue';
import View from './pages/View.vue';
import Utility from './pages/Utility.vue';
import Music from './pages/Music.vue';
import Board from './pages/Board.vue';
import Afterlife from './pages/Afterlife.vue';
import Lib from './pages/Lib.vue';
import Setup from './pages/Setup.vue';

const PAGES = { home: Home, guide: Guide, kill: Styles, voice: Styles, gun: Styles, swap: Swap, cues: Cues, effects: Effects, icon: Icon, crosshair: Crosshair, flash: Flash, hud: Hud, magnifier: Magnifier, view: View, utility: Utility, music: Music, board: Board, afterlife: Afterlife, lib: Lib, set: Setup };
const failed = ref(''), main = ref<HTMLElement>();
const page = computed(() => PAGES[ui.page]);
const isFn = computed(() => DIR.some(([, l]) => l.includes(ui.page as FnId)));

onMounted(async () => {
  if (inApp) void import('@tauri-apps/api/webview').then(({ getCurrentWebview }) => getCurrentWebview().onDragDropEvent(({ payload: p }) => { box.over = p.type === 'enter' || p.type === 'over'; if (p.type === 'drop' && ui.page !== 'guide') void take(p.paths); }));
  try { await start(); } catch (e) { failed.value = String(e); }
});
onErrorCaptured(e => { console.error(e); failed.value = String(e); return false; });
watchEffect(() => {
  if (!ui.ready) return;
  const f = EFFECTS[effectAt()], r = document.documentElement.style;
  r.setProperty('--a', css(f.a));
  r.setProperty('--b', css(f.b));
  r.setProperty('--on', f.a[0] * 0.3 + f.a[1] * 0.6 + f.a[2] * 0.1 > 0.34 ? '#0a090c' : '#fff');
  document.body.className = [s.general.bigText && 'bigtxt', ui.page === 'guide' && 'guiding', stage.show && 'show', ui.menu && 'menu'].filter(Boolean).join(' ');
});
watch(() => ui.page, () => { hush(); stopShow(); main.value?.scrollTo(0, 0); });
// 从搜索跳过来的：滚到那一项，亮一下
watch(() => ui.seek, async k => {
  if (!k) return;
  await nextTick();
  await nextTick();
  const e = [...(main.value?.querySelectorAll<HTMLElement>('.row>span,.sl>span,.fold,.pane>span,h2') ?? [])].find(x => (x.firstChild?.textContent ?? '').trim() === k.name);
  const t = e?.closest<HTMLElement>('.row,.sl') ?? e;
  t?.scrollIntoView({ block: 'center' });
  t?.classList.add('found-it');
  setTimeout(() => t?.classList.remove('found-it'), 1800);
});

addEventListener('click', e => { if (stage.show) { stopShow(); e.stopPropagation(); } }, true);
addEventListener('keydown', e => {
  if (stage.show) { stopShow(); if (e.key === 'Escape') return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && !(e.target as HTMLElement).matches?.('input[type=text],input:not([type])')) { e.preventDefault(); return void undo(); }
  if (/^[1-6]$/.test(e.key) && !e.ctrlKey && !e.altKey && ui.ready && visible() && !(e.target as HTMLElement).matches?.('input,select') && ui.help === null) kill(e.key === '6' ? 1 : +e.key, { head: e.key === '6' });
});
</script>
<template>
  <div v-if="failed" class="fail"><h1>界面打不开</h1><p>设置没有丢。关掉这个窗口再打开一次；还是不行，就重启软件。</p><small>{{ failed }}</small></div>
  <template v-else-if="ui.ready">
    <Stage />
    <Top />
    <Dir v-if="ui.page !== 'guide'" />
    <main id="main" ref="main"><component :is="page" :key="ui.page" v-bind="isFn && page === Styles ? { fn: ui.page } : {}" /></main>
    <div v-if="box.over && ui.page !== 'lib'" id="dropping"><b>{{ ui.page === 'music' || ui.page === 'board' ? '松手就加进来' : '松手就装' }}</b></div>
    <div id="quit">点一下任意位置，回到设置</div>
    <div id="toast" role="status" :class="{ on: msg.on, up: ui.page === 'home' }">{{ msg.text }}<button v-if="msg.button" :tabindex="msg.on ? 0 : -1" @click="msg.on = false; msg.act()">{{ msg.button }}</button></div>
    <Help v-if="ui.help !== null" />
  </template>
</template>
