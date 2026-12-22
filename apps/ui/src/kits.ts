// 整套搭配：一次把声音和画面都换好。用的哪一套不另外记，拿现在的设置去比就知道。
import type { FnId } from './catalog';
import { FN } from './catalog';
import type { EffectPreset } from './gen/EffectPreset';
import type { Settings } from './gen/Settings';
import { fill } from './fnswitch';
import { styles } from './sound';

export interface Kit { id: string; name: string; say: string; effect: EffectPreset; on: FnId[]; packs: string[]; strength?: number; scale?: number }
const LOUD: FnId[] = ['kill', 'gun', 'swap', 'cues', 'effects', 'icon', 'crosshair', 'flash', 'hud'];
export const KITS: Kit[] = [
  { id: 'hot', name: '热血连杀', say: '火花旋刃，音效拉满', effect: 'impactSparks', on: LOUD, packs: ['塑水', 'CF'] },
  { id: 'cyber', name: '赛博风暴', say: '闪电配冷色，像科幻片', effect: 'blueStorm', on: LOUD, packs: ['莲华', '21冠军'] },
  { id: 'focus', name: '专心上分', say: '只留准心和小图标', effect: 'liteCompetitive', on: ['kill', 'cues', 'effects', 'icon', 'crosshair', 'hud'], packs: ['CF', '塑水'], strength: 0.55, scale: 0.65 },
  { id: 'sound', name: '只要声音', say: '画面不动，只换声音', effect: 'neonPulse', on: ['kill', 'gun', 'swap', 'cues'], packs: ['21冠军', 'CF'] },
];
/** 这些由整套搭配管，其余（放大、音乐、开麦等）不碰 */
const MANAGED: FnId[] = ['kill', 'voice', 'gun', 'swap', 'cues', 'effects', 'icon', 'crosshair', 'flash', 'hud'];

export function applyKit(s: Settings, k: Kit) {
  for (const id of MANAGED) FN[id].on(s).forEach(x => (x.on = k.on.includes(id)));
  for (const id of k.on) fill(s, id);
  s.effects.preset = k.effect;
  s.effects.strength = k.strength ?? 1;
  const have = styles('kill'), pack = k.packs.find(p => have.includes(p));
  if (pack) { s.killSound.style = pack; s.killSound.perWeapon = {}; }
  s.killIcon.look.scale = k.scale ?? 1;
  if (s.killIcon.style) s.killIcon.perStyle[s.killIcon.style] = { ...s.killIcon.look };
}
export const kitNow = (s: Settings) => KITS.find(k => { const t: Settings = JSON.parse(JSON.stringify(s)); applyKit(t, k); return JSON.stringify(sorted(t)) === JSON.stringify(sorted(s)); });
const sorted = (v: unknown): unknown => (v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1)).map(([k, x]) => [k, sorted(x)])) : v);
