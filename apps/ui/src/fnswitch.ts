import { FN, GUNS, type FnId } from './catalog';
import type { Cue } from './gen/Cue';
import type { Settings } from './gen/Settings';
import type { StylePick } from './gen/StylePick';
import type { SoundKind } from './gen/SoundKind';
import { styles } from './sound';
import { lib, s } from './store';

export const isOn = (id: FnId) => FN[id].on(s).some(x => x.on);
export function setOn(id: FnId, v: boolean) {
  FN[id].on(s).forEach(x => (x.on = v));
  if (v) fill(s, id);
}
/** 刚打开、还什么都没选的功能，先挑好一套，免得打开了却没动静 */
export function fill(t: Settings, id: FnId) {
  const one = (m: StylePick, kind: SoundKind) => { if (!m.style && !Object.values(m.perWeapon).some(Boolean)) m.style = styles(kind)[0] ?? null; };
  if (id === 'kill') one(t.killSound as StylePick, 'kill');
  if (id === 'voice') one(t.killVoice, 'voice');
  if (id === 'gun') one(t.gunSound as unknown as StylePick, 'gun');
  if (id === 'swap') { one(t.switchSound, 'switch'); one(t.reloadSound, 'reload'); }
  // 放大镜没勾枪、持枪位置一个都没有，打开了也不会有反应
  if (id === 'magnifier' && !t.magnifier.weapons.length) t.magnifier.weapons = GUNS.flatMap(([, l]) => l).filter(g => !/^(knife|taser|hegrenade|molotov|incgrenade)$/.test(g.id)).map(g => g.id);
  if (id === 'view' && !t.viewmodel.presets.length) {
    t.viewmodel.presets = ([['默认', 'f5', 60, 1, 1, -1], ['电竞常用', 'f6', 68, 2.5, 0, -1.5], ['靠右靠下', 'f7', 68, 2.5, -2, -2]] as const).map(([name, key, fov, x, y, z]) => ({ name, key, fov, x, y, z }));
    t.viewmodel.cycleKey ??= 'capslock';
  }
  if (id === 'cues' && !t.cues.death && !Object.keys(t.cues.styles).length && !Object.keys(t.cues.grenades).length) {
    t.cues.death = styles('death')[0] ?? null;
    for (const c of ['roundWin', 'roundLose', 'mvp', 'bombPlanted', 'lowHealth'] as Cue[]) {
      const p = lib.sounds.find(x => x.kind === 'cue' && x.cues.includes(c));
      if (p) t.cues.styles[c] = p.name;
    }
  }
}
