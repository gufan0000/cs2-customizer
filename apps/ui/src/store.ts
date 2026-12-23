// 界面的状态。设置直接改 s，改完自动存、自动进撤销记录；不用在每个控件里写保存。
import { computed, nextTick, reactive, ref, watch } from 'vue';
import { call, connect, onPush } from './core';
import type { Hello } from './gen/Hello';
import type { Library } from './gen/Library';
import type { LegacyReport } from './gen/LegacyReport';
import type { Settings } from './gen/Settings';
import type { Status } from './gen/Status';
import type { UpdateInfo } from './gen/UpdateInfo';
import type { PageId, SetTab } from './catalog';

export const s = reactive({}) as Settings;
export const status = reactive({}) as Status;
export const lib = reactive<Library>({ sounds: [], icons: [], flashImages: [] });
export const ui = reactive({ ready: false, lost: false, name: '', version: '', page: 'home' as PageId, setTab: 'general' as SetTab, step: 1, menu: false, help: null as string | null, imported: null as LegacyReport | null, update: null as UpdateInfo | null, songSites: [] as string[], sampleSong: null as string | null, links: {} as Record<string, string>, seek: null as Seek | null });

const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v));
let rev = 0;
/** 上一次记下来的样子，撤销用 */
let known = '';
/** 核心那边现在的样子 */
let saved = '';
const past = ref<string[]>([]);
export const canUndo = computed(() => past.value.length > 0);
let timer = 0;

function put(next: Settings) {
  // 逐项换掉而不是整个换，别处拿着的引用才不会断
  for (const k in next) (s as unknown as Record<string, unknown>)[k] = (next as unknown as Record<string, unknown>)[k];
}
function mark() {
  const now = JSON.stringify(s);
  if (now === known) return;
  past.value.push(known);
  if (past.value.length > 60) past.value.shift();
  known = now;
}
let sending: Promise<void> = Promise.resolve();
function push() {
  sending = sending.then(async () => {
    const now = JSON.stringify(s);
    if (now === saved) return;
    try {
      rev = await call<number>({ cmd: 'setSettings', base: rev, settings: JSON.parse(now) });
      saved = now;
    } catch (e) {
      // 核心那边已经是别的样子了：拿最新的回来，别把别处的改动盖掉
      const h = await call<Hello>({ cmd: 'hello' });
      rev = h.rev;
      put(h.settings);
      saved = known = JSON.stringify(s);
      toast(typeof e === 'string' ? e : '没改成，已经换回软件里现在的设置');
    }
  });
  return sending;
}
export const flush = () => (clearTimeout(timer), mark(), push());
export async function undo() {
  mark();
  const p = past.value.pop();
  if (!p) return toast('没有可以撤销的了');
  known = p;
  put(JSON.parse(p));
  await nextTick();
  clearTimeout(timer);
  push();
  toast('已撤销');
}
/** 素材改名、删除以后，以前的记录里还是旧名字，退回去会没声音 */
export const clearUndo = () => (past.value = []);
/** 改一件事并告诉用户，附一个撤销按钮 */
export function edit(f: () => void, say?: string) {
  mark();
  f();
  mark();
  if (say) toast(say, '撤销', undo);
}

export const msg = reactive({ text: '', button: '', on: false, act: () => {} });
let mt = 0;
export function toast(text: string, button = '', act: () => void = () => {}) {
  Object.assign(msg, { text, button, act, on: true });
  clearTimeout(mt);
  mt = window.setTimeout(() => (msg.on = false), button ? 5000 : 2600);
}

/** 跳过去以后要找到的那一项。more：收在哪个折叠里；gun：选中哪把枪 */
export interface Seek { name: string; more?: string; gun?: string }
export function go(page: PageId, tab?: SetTab, seek?: Seek) {
  ui.page = page;
  ui.menu = false;
  ui.seek = seek ?? null;
  if (tab) ui.setTab = tab;
}
export const refreshLib = async () => Object.assign(lib, await call<Library>({ cmd: 'library' }));

export async function start() {
  await connect();
  onPush(p => {
    if (p.type === 'status') Object.assign(status, p.status);
    else if (p.type === 'libraryChanged') void refreshLib();
    else if (p.type === 'say') toast(p.text);
    else if (p.type === 'update') ui.update = p.info;
    else if (p.type === 'settings' && p.rev > rev && JSON.stringify(s) === saved) {
      rev = p.rev;
      put(copy(p.settings));
      // 要按自己这份来记：核心两条路送来的字段顺序不一样，会当成又改过
      saved = known = JSON.stringify(s);
    }
  });
  const h = await call<Hello>({ cmd: 'hello' });
  rev = h.rev;
  Object.assign(status, h.status);
  put(h.settings);
  known = saved = JSON.stringify(s);
  ui.version = h.version;
  document.title = ui.name = h.name;
  Object.assign(ui, { imported: h.imported, songSites: h.songSites, sampleSong: h.sampleSong, links: h.links });
  ui.page = s.general.onboarded ? 'home' : 'guide';
  await refreshLib();
  ui.update = await call<UpdateInfo | null>({ cmd: 'updateInfo' }).catch(() => null);
  watch(s, () => { clearTimeout(timer); timer = window.setTimeout(flush, 200); }, { deep: true });
  addEventListener('pagehide', () => void flush());
  ui.ready = true;
}
