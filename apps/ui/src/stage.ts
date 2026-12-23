// 背后那块画面：试看击杀、闪光、放大都从这里走。整个界面只有一份。
import { reactive } from 'vue';
import { call } from './core';
import { EFFECTS, Fx } from './fx';
import type { Preview } from './gen/Preview';
import { flush, s, toast, ui } from './store';
import { STAGE } from './catalog';

export let fx: Fx;
export const stage = reactive({ show: false, feed: [] as { id: number; who: string }[], shout: '', beat: 0, hit: 0, flashHud: false, on: true });
export const effectAt = () => Math.max(0, EFFECTS.findIndex(e => e.key === s.effects.preset));
export const hex = (c: string) => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16) / 255);

export async function mount(gl: HTMLCanvasElement, two: HTMLCanvasElement) {
  fx = new Fx(gl, two);
  await fx.load('local/scene.jpg');
}
export const iconLook = () => (s.killIcon.style && s.killIcon.perStyle[s.killIcon.style]) || s.killIcon.look;

export interface KillOpt { who?: string; head?: boolean; quiet?: boolean; weapon?: string | null; force?: 'icon' | 'fx' | 'both' }
let id = 0, ht = 0;
export function kill(n: number, o: KillOpt = {}) {
  const e = s.effects, look = iconLook(), fit = Math.min(1, innerHeight / 860, innerWidth / 520);
  Object.assign(fx, { mode: effectAt(), power: e.strength, w: e.width, hold: 1500, scale: look.scale * fit, icon: s.killIcon.style ?? '', fps: look.fps ?? 0 });
  const icon = s.killIcon.on || o.force === 'icon' || o.force === 'both', eff = e.on || o.force === 'fx' || o.force === 'both';
  fx.kill(Math.min(n, 5), !!o.head, { icon, fx: eff });
  if (!o.quiet) void call({ cmd: 'preview', what: { type: 'kill', streak: n, headshot: !!o.head, weapon: o.weapon ?? null } }).catch(() => {});
  if (icon) { stage.shout = o.head ? '爆头' : ['', '一杀', '双杀', '三杀', '四杀', '五杀'][Math.min(n, 5)]; stage.beat++; }
  stage.feed.push({ id: ++id, who: o.who ?? '对手' });
  if (stage.feed.length > 5) stage.feed.shift();
  const mine = id;
  setTimeout(() => { const i = stage.feed.findIndex(f => f.id === mine); if (i >= 0) stage.feed.splice(i, 1); }, 4200);
  stage.hit = o.head ? 6 : n;
  stage.flashHud = true;
  clearTimeout(ht);
  ht = window.setTimeout(() => { stage.hit = 0; stage.flashHud = false; }, 700);
}
let run: number[] = [];
/** 五连杀：界面全部退场，整屏演一遍 */
export function rampage() {
  if (run.length) return stopShow();
  stage.show = true;
  stage.feed = [];
  ['Ryan', 'Vlad', 'Moe', 'Kane', 'Finn'].forEach((who, i) => run.push(window.setTimeout(() => kill(i + 1, { who, force: 'both' }), 260 + i * 1150 + (i === 4 ? 250 : 0))));
  run.push(window.setTimeout(stopShow, 7300));
}
export function stopShow() {
  run.forEach(clearTimeout);
  run = [];
  if (stage.show) stage.show = false;
}
const FLASHES = ['standard', 'blur', 'rainbow', 'wave', 'flicker', 'spiral', 'particles', 'pulse', 'halo'];
export const blind = () => fx.blind(hex(s.flash.color), s.flash.opacity, s.flash.fadeOut ? s.flash.fadeMs / 1000 : 0.01, FLASHES.indexOf(s.flash.style), s.flash.fadeIn);
/** 在桌面上真放一次，用的就是进游戏那一套画面 */
export async function real(what: Preview) {
  await flush();
  await call({ cmd: 'preview', what }).catch(e => toast(typeof e === 'string' ? e : '没放出来，把软件退出再打开试试'));
}
export function scope(on: boolean) { fx.scope(on ? s.magnifier.zoom : 1); }
export const visible = () => STAGE.includes(ui.page);
