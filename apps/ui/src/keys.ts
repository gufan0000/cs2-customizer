// 按键的名字和冲突。存的是小写名字，显示的是中文
import { s } from './store';

const SHOW: Record<string, string> = { mouse1: '鼠标左键', mouse2: '鼠标右键', mouse3: '鼠标中键', mouse4: '鼠标侧键（后）', mouse5: '鼠标侧键（前）', capslock: '大写锁定', space: '空格', enter: '回车', tab: 'Tab', backspace: '退格', delete: 'Delete', insert: 'Insert', home: 'Home', end: 'End', pageup: 'PageUp', pagedown: 'PageDown', up: '↑', down: '↓', left: '←', right: '→', scrolllock: 'ScrollLock', pause: 'Pause' };
export function keyName(k: string | null) {
  if (!k) return '没设';
  return k.toLowerCase().split('+').map(p => SHOW[p] ?? (p.startsWith('num') && p.length > 3 ? '小键盘 ' + p.slice(3) : { ctrl: 'Ctrl', alt: 'Alt', shift: 'Shift', win: 'Win' }[p] ?? p.toUpperCase())).join(' + ');
}
const CODE: Record<string, string> = { Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Semicolon: ';', Quote: "'", Comma: ',', Period: '.', Slash: '/', Backslash: '\\', Backquote: '`', ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', NumpadAdd: 'num+', NumpadSubtract: 'num-', NumpadMultiply: 'num*', NumpadDivide: 'num/', NumpadDecimal: 'num.', NumpadEnter: 'numenter' };
export function readKey(e: KeyboardEvent): string | null {
  const c = e.code;
  if (/^(Control|Shift|Alt|Meta)/.test(c)) return null;
  const k = CODE[c] ?? c.replace(/^Key|^Digit/, '').replace(/^Numpad/, 'num').toLowerCase();
  return (e.ctrlKey ? 'ctrl+' : '') + (e.altKey ? 'alt+' : '') + (e.shiftKey ? 'shift+' : '') + (e.metaKey ? 'win+' : '') + k;
}
export const readMouse = (e: PointerEvent) => ['mouse1', 'mouse3', 'mouse2', 'mouse4', 'mouse5'][e.button] ?? 'mouse1';

/** 游戏自己也在用的键。按下去两边都会动，要提醒一声 */
const GAME: Record<string, string> = { w: '往前走', a: '往左走', s: '往后退', d: '往右走', space: '跳', r: '换弹', e: '拆包、捡枪', f: '看枪', g: '丢枪', b: '买东西', q: '切回上一把', tab: '看比分', mouse1: '开枪', 1: '换主武器', 2: '换手枪', 3: '换刀', 4: '拿投掷物', 5: '拿 C4' };
export const gameUse = (k: string | null) => (k ? GAME[k.toLowerCase()] ?? null : null);

export interface KeyUse { name: string; on: boolean; get: () => string | null; set: (k: string | null) => void }
/** 软件里用到的全部按键。快捷键页和冲突提示都从这里取 */
export function keyUses(): KeyUse[] {
  const one = <T extends object>(name: string, o: T, k: keyof T, on: boolean): KeyUse => ({ name, on, get: () => o[k] as string | null, set: v => ((o[k] as string | null) = v) });
  return [
    one('右键放大', s.magnifier, 'key', s.magnifier.on),
    one('右键放大（备用键）', s.magnifier, 'secondKey', s.magnifier.on),
    one('换灵敏度借用的键', s.magnifier, 'syncKey', s.magnifier.on && s.magnifier.sensSync),
    one('切换持枪位置', s.viewmodel, 'cycleKey', s.viewmodel.on),
    ...s.viewmodel.presets.map(p => one(`持枪位置：${p.name}`, p, 'key', s.viewmodel.on)),
    one('自动换持枪位置', s.viewmodel, 'autoKey', s.viewmodel.on && s.viewmodel.auto),
    one('道具瞄点菜单', s.utility, 'key', s.utility.on),
    ...s.soundboard.slots.map(p => one(`放声音：${p.name}`, p, 'key', s.soundboard.on)),
    one('停止放声音', s.soundboard, 'stopKey', s.soundboard.on),
  ];
}
export const usedBy = (k: string | null) => (k ? keyUses().filter(u => u.on && u.get()?.toLowerCase() === k.toLowerCase()).map(u => u.name) : []);
