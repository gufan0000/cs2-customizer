<script setup lang="ts">
// 波形。levels 给一串就并排画，正在放的那段会跟着亮
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import type { SoundKind } from '../gen/SoundKind';
import { curve, head } from '../sound';
import { s } from '../store';
const p = defineProps<{ kind: SoundKind; name: string; weapon?: string | null; levels: number[]; big?: boolean }>();
const el = ref<HTMLCanvasElement>();
let data: number[][] = [], raf = 0;
function draw() {
  cancelAnimationFrame(raf);
  const c = el.value;
  if (!c) return;
  const d = Math.min(devicePixelRatio, 2), w = (c.width = c.clientWidth * d), h = (c.height = c.clientHeight * d), x = c.getContext('2d')!, st = getComputedStyle(document.documentElement);
  const A = st.getPropertyValue('--a'), B = st.getPropertyValue('--b'), n = p.levels.length;
  let live = false;
  p.levels.forEach((lv, k) => {
    const pk = data[lv - 1] ?? [];
    if (!pk.length) return;
    const x0 = (k * w) / n, W = w / n - (n > 1 ? 26 * d * 0.5 : 0), t = (performance.now() - head.at) / 1200, on = head.key === p.kind + p.name && head.level === lv && t < 1;
    if (on) live = true;
    pk.forEach((v, i) => {
      const q = i / pk.length, near = on ? Math.exp(-(((q - t) * 14) ** 2)) : 0, H = ((v / 255) * (p.big ? 0.5 + lv * 0.1 : 1) + near * 0.12) * h * (p.big ? 0.76 : 0.95) + 2;
      x.fillStyle = on && q < t ? B : A;
      x.globalAlpha = on ? 1 : 0.85;
      x.fillRect(x0 + q * W, p.big ? h * 0.44 - H / 2 : h - H, (W / pk.length) * 0.58, H);
    });
  });
  if (live) raf = requestAnimationFrame(draw);
}
const load = async () => { const { kind, name } = p; const got = await curve(kind, name, p.weapon ?? null); if (name === p.name) { data = got; draw(); } };
watch(() => [p.name, p.weapon, p.kind], () => seen && load());
watch([() => head.at, () => s.effects.preset], () => requestAnimationFrame(draw));
const ro = new ResizeObserver(draw);
// 看得到才去算，素材多的时候不会一口气全解码
const io = new IntersectionObserver(e => { if (e.some(x => x.isIntersecting)) { io.disconnect(); seen = true; void load(); } });
let seen = false;
onMounted(() => { ro.observe(el.value!); io.observe(el.value!); });
onBeforeUnmount(() => { ro.disconnect(); io.disconnect(); cancelAnimationFrame(raf); });
</script>
<template><canvas ref="el" aria-hidden="true"></canvas></template>
