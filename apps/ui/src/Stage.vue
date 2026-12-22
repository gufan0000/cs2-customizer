<script setup lang="ts">
// 背后的画面：底图、特效、图标、准心、击杀提示。除了最前面的准心，都只是给人看效果
import { computed, onBeforeUnmount, onMounted, ref, watch, watchEffect } from 'vue';
import { HUD_COLORS, STAGE } from './catalog';
import { crossSvg } from './cross';
import { fx, iconLook, mount, stage } from './stage';
import { s, ui } from './store';

const gl = ref<HTMLCanvasElement>(), two = ref<HTMLCanvasElement>(), shout = ref<HTMLElement>(), xh = ref<SVGElement>(), size = ref([innerWidth, innerHeight]), up = ref(false);
const on = computed(() => STAGE.includes(ui.page)), look = computed(() => on.value && !['home', 'guide'].includes(ui.page));
const calm = matchMedia('(prefers-reduced-motion:reduce)').matches;
/** 画面里准心和图标的位置：避开左边的功能表和右边的设置栏 */
const at = computed(() => {
  const [w, h] = size.value, sm = w <= 760, g = ui.page === 'guide', nar = w <= 1080, L = sm || g ? 0 : nar ? 232 : 280, pw = nar ? 346 : 396;
  const cx = sm ? 0.5 : g ? 0.72 : look.value ? (L + (w - pw - L) / 2) / w : (L + (w - L) / 2 - 90) / w;
  const cy = sm ? 0.17 : look.value ? 0.38 : 0.3;
  const o = iconLook(), y = look.value ? (sm ? 0.3 : Math.min(0.86, Math.max(0.1, cy + o.y / 1080))) : sm ? 0.32 : g ? 0.5 : 0.47;
  const x = look.value && !sm ? cx + (o.x / 1080) * (h / w) : cx;
  return { cx, cy, x, y, L, pw, sm, w, h };
});
watchEffect(() => { if (up.value) fx.aim([at.value.cx, at.value.cy], [at.value.x, at.value.y]); });
watchEffect(() => { if (up.value) { fx.calm = s.general.calmUi || calm; fx.dimTo = on.value ? 0 : 1; fx.wake(); } });
const cross = computed(() => (s.crosshair.on || ui.page === 'crosshair' ? crossSvg(s.crosshair) : ''));
const hud = computed(() => {
  if (!s.hud.on && ui.page !== 'hud') return '#fff';
  const r = stage.flashHud && s.hud.rulesOn ? s.hud.rules.find(x => x.on && x.when === 'kill') : null, c = r ? r.color : s.hud.base;
  return c ? HUD_COLORS[c][1] : '#fff';
});
watch(() => stage.beat, () => {
  const e = shout.value!, a = at.value, lv = Math.max(1, Math.min(5, stage.hit)), px = look.value && !a.sm ? 88 : Math.min(a.w / 6, 92 + lv * 14);
  e.textContent = stage.shout;
  e.style.fontSize = px + 'px';
  if (look.value && !a.sm) {
    const R = 176 * fx.scale, y = a.y * a.h + R + 46;
    e.style.left = a.x * a.w - e.offsetWidth / 2 + 'px';
    e.style.top = (y < a.h - 50 ? y : a.y * a.h - R - 46) + 'px';
  } else {
    e.style.left = a.sm ? '16px' : `${a.x * a.w + 200 * Math.min(1, a.h / 860)}px`;
    e.style.top = a.sm ? '13%' : a.y * 100 + '%';
  }
  e.getAnimations().forEach(x => x.cancel());
  if (ui.page !== 'guide') e.animate([{ opacity: 0, transform: 'translate(120px,-50%) scale(1.5)', easing: 'cubic-bezier(.1,.9,.2,1)' }, { opacity: 1, transform: 'translate(0,-50%) scale(1)', offset: 0.12 }, { opacity: 1, transform: 'translate(-8px,-50%) scale(1)', offset: 0.82, easing: 'ease-in' }, { opacity: 0, transform: 'translate(-60px,-50%) scale(.96)' }], { duration: fx.hold + 250 });
});
// 准心杀人时的动画，只求看得出是哪一种；游戏里的由核心画
const T = 'translate(-50%,-50%)', K = (...v: string[]) => v.map(x => ({ transform: `${T} ${x}` }));
const KILLS: Record<string, Keyframe[]> = {
  pulse: K('scale(1)', 'scale(1.7)', 'scale(1)'), multiPulse: K('scale(1)', 'scale(1.6)', 'scale(1)', 'scale(1.4)', 'scale(1)', 'scale(1.2)', 'scale(1)'), rotate: K('rotate(0)', 'rotate(180deg)'),
  shake: K('translate(0)', 'translate(5px,-4px)', 'translate(-5px,3px)', 'translate(3px,4px)', 'translate(0)'), explosion: K('scale(1)', 'scale(2.6)', 'scale(1)'), shatter: K('scale(1) rotate(0)', 'scale(2) rotate(40deg)', 'scale(1) rotate(0)'),
  xOverlay: K('rotate(0) scale(1)', 'rotate(45deg) scale(1.5)', 'rotate(0) scale(1)'), xFlash: K('rotate(45deg) scale(1.4)', 'rotate(45deg) scale(1)', 'rotate(0)'),
  rainbowWave: [{ filter: 'hue-rotate(0)' }, { filter: 'hue-rotate(360deg)' }], neonWave: [{ filter: 'none' }, { filter: 'drop-shadow(0 0 10px #fff) drop-shadow(0 0 22px var(--a))' }, { filter: 'none' }],
};
watch(() => stage.hit, n => { const k = KILLS[s.crosshair.onKill]; if (n && k && cross.value && !calm) xh.value?.animate(k, { duration: 420, easing: 'ease-out' }); });
watch(() => s.crosshair.onKill, () => { const k = KILLS[s.crosshair.onKill]; if (k && ui.page === 'crosshair' && !calm) xh.value?.animate(k, { duration: 420, easing: 'ease-out' }); });
watch(() => ui.page, () => { fx.em = null; stage.feed = []; shout.value?.getAnimations().forEach(x => x.cancel()); });
const resize = () => (size.value = [innerWidth, innerHeight]);
onMounted(async () => {
  addEventListener('resize', resize);
  await mount(gl.value!, two.value!);
  up.value = true;
  dispatchEvent(new Event('stage-ready'));
});
onBeforeUnmount(() => removeEventListener('resize', resize));
</script>
<template>
  <canvas id="gl" ref="gl" aria-hidden="true"></canvas>
  <canvas id="fx" ref="two" aria-hidden="true"></canvas>
  <div id="stage" :class="{ off: !on }" aria-hidden="true">
    <svg id="xh" ref="xh" :class="ui.page === 'crosshair' && !calm && s.crosshair.motion !== 'none' ? 'm-' + s.crosshair.motion : ''" viewBox="-100 -100 200 200" :style="{ left: at.cx * 100 + '%', top: at.cy * 100 + '%' }" v-html="cross"></svg>
    <div id="shout" ref="shout"></div>
    <div id="feed" :style="{ right: look && !at.sm ? at.pw + 16 + 'px' : '' }"><div v-for="f in stage.feed" :key="f.id">你<svg viewBox="0 0 120 30"><path d="M0 12h46v-3h8V4h30v5h6l24 3 6 14-12 2-10-9H76l-5 9h-9l3-9H46v-3H0z" /></svg>{{ f.who }}</div></div>
    <div v-if="ui.page !== 'guide'" id="hud" :style="{ '--hud': hud, left: (at.sm ? 16 : at.L + 4) + 'px', top: at.sm ? '38vh' : '82px' }"><span>100<small>生命</small></span><span>30<small>/ 120</small></span></div>
  </div>
</template>
