import { reactive } from 'vue';
import { call } from './core';
import type { Preview } from './gen/Preview';
import type { SoundKind } from './gen/SoundKind';
import { lib, s, toast } from './store';

/** 正在试听哪一声，波形跟着走 */
export const head = reactive({ key: '', level: 0, at: 0 });
export function play(what: Preview) {
  if (!s.volume.master) return toast('总音量是 0，先调大一点', '调到 60%', () => { s.volume.master = 0.6; play(what); });
  if (what.type === 'sound') Object.assign(head, { key: what.kind + what.style, level: what.level, at: performance.now() });
  void call({ cmd: 'preview', what }).catch(e => toast(typeof e === 'string' ? e : '这一声放不出来'));
}
/** 长的声音不用等它放完：换页、收起面板时停掉 */
export const hush = () => void call({ cmd: 'stopPreview' }).catch(() => {});
export const styles = (kind: SoundKind, weapon?: string) => [...new Set(lib.sounds.filter(p => p.kind === kind && (!weapon || !p.weapon || p.weapon === weapon)).map(p => p.name))];
const peaks = new Map<string, Promise<number[][]>>();
export function curve(kind: SoundKind, style: string, weapon: string | null) {
  const k = [kind, style, weapon].join('/');
  if (!peaks.has(k)) peaks.set(k, call<number[][]>({ cmd: 'peaks', kind, style, weapon }).catch(() => []));
  return peaks.get(k)!;
}
export const dropCurves = () => peaks.clear();
