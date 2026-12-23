// 素材装好以后怎么用上：一套素材该填到设置的哪几处，只在这里写一遍
import type { Cue } from './gen/Cue';
import type { CueGroup } from './gen/CueGroup';
import type { Installed } from './gen/Installed';
import type { Shelf } from './gen/Shelf';
import type { SoundKind } from './gen/SoundKind';
import type { StylePick } from './gen/StylePick';
import { type FnId, THROWN } from './catalog';
import { lib, s } from './store';

export const KIND: Record<SoundKind, string> = { kill: '击杀音效', voice: '击杀语音', gun: '枪声', switch: '切枪声', reload: '换弹声', death: '被击杀', grenade: '投掷物', cue: '回合和 C4', flash: '闪光' };
export const GO: Record<SoundKind, FnId> = { kill: 'kill', voice: 'voice', gun: 'gun', switch: 'swap', reload: 'swap', death: 'cues', grenade: 'cues', cue: 'cues', flash: 'flash' };
export const shelfName = (x: Shelf) => (x.type === 'sound' ? KIND[x.kind] : x.type === 'icon' ? '击杀图标' : '闪光图');
export const shelfPage = (x: Shelf): FnId => (x.type === 'sound' ? GO[x.kind] : x.type === 'icon' ? 'icon' : 'flash');

export const CUES: [CueGroup, string, [Cue, string][]][] = [
  ['round', '回合', [['roundStart', '回合开始'], ['roundAction', '可以行动了'], ['roundWin', '回合胜利'], ['roundLose', '回合失败'], ['mvp', '拿到 MVP'], ['assist', '助攻']]],
  ['bomb', 'C4', [['bombPlanted', '安放'], ['bombDefused', '拆除'], ['bombExploded', '爆炸']]],
  ['match', '整场比赛', [['matchStart', '比赛开始'], ['halftime', '半场换边'], ['matchEnd', '比赛结束']]],
];
export const cueName = (c: Cue) => (c === 'lowHealth' ? '血量低' : CUES.flatMap(g => g[2]).find(x => x[0] === c)?.[1] ?? c);
const groupOf = (c: Cue): CueGroup => (c === 'lowHealth' ? 'lowHealth' : CUES.find(g => g[2].some(x => x[0] === c))![0]);
const open = (g: CueGroup) => { s.cues.on = true; s.cues.off = s.cues.off.filter(x => x !== g); };
const PICKS = { kill: 'killSound', voice: 'killVoice', gun: 'gunSound', switch: 'switchSound', reload: 'reloadSound' } as const;
export const pickOf = (k: SoundKind) => (k in PICKS ? (s[PICKS[k as keyof typeof PICKS]] as unknown as StylePick) : null);

/** 把这一套用上，对应的功能也打开 */
export function wear(x: Installed) {
  const { shelf: at, name } = x;
  if (at.type === 'icon') { s.killIcon.on = true; s.killIcon.style = name; s.killIcon.hidden = s.killIcon.hidden.filter(n => n !== name); return; }
  if (at.type === 'flashImage') { s.flash.on = true; s.flash.image = name; return; }
  const pick = pickOf(at.kind);
  if (pick) {
    pick.on = true;
    if (!x.weapons.length) pick.style = name;
    for (const w of x.weapons) if (pick.style !== name) pick.perWeapon[w] = name; else delete pick.perWeapon[w];
    return;
  }
  if (at.kind === 'death') { open('death'); s.cues.death = name; }
  if (at.kind === 'grenade') { open('grenade'); for (const w of x.weapons.length ? x.weapons : ['hegrenade', 'molotov', 'incgrenade', ...THROWN.map(g => g.id)]) s.cues.grenades[w] = name; }
  if (at.kind === 'flash') Object.assign(s.flash, { on: true, sound: true, soundStyle: name });
  if (at.kind === 'cue') for (const c of lib.sounds.find(p => p.kind === 'cue' && p.name === name)?.cues ?? []) { open(groupOf(c)); s.cues.styles[c] = name; }
}
/** 一起用上会不会互相顶掉。同一处只能用一套 */
export function together(l: Installed[]) {
  const seen = new Set<string>();
  return l.every(x => (x.weapons.length ? x.weapons : ['']).every(w => { const k = JSON.stringify(x.shelf) + w; return !seen.has(k) && seen.add(k); }));
}
