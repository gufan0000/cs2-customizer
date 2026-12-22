// 和核心说话的唯一出口。装在 Tauri 里由外壳转给核心；在普通浏览器里打开（开发用）换成假核心。
import type { Call } from './gen/Call';
import type { Push } from './gen/Push';

type Listener = (p: Push) => void;
const listeners = new Set<Listener>();
export const onPush = (f: Listener) => (listeners.add(f), () => listeners.delete(f));
export const emit = (p: Push) => listeners.forEach(f => f(p));

export const inApp = '__TAURI_INTERNALS__' in window;
let send: (c: Call) => Promise<unknown> = async () => { throw '还没有连上软件的后台'; };

export async function connect() {
  if (inApp) {
    const [{ invoke }, { listen }] = await Promise.all([import('@tauri-apps/api/core'), import('@tauri-apps/api/event')]);
    await listen<string>('push', e => emit(JSON.parse(e.payload)));
    send = async c => JSON.parse(await invoke<string>('call', { body: JSON.stringify(c) }));
  } else if (import.meta.env.DEV) {
    send = (await import('./mock')).call;
  }
}
export const call = <T = null>(c: Call) => send(c) as Promise<T>;

/** 选文件或文件夹。取消返回空 */
export async function choose(folder = false): Promise<string[]> {
  if (!inApp) return [];
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<string[]>('choose', { folder });
}
/** 存到哪。取消返回空 */
export async function chooseSave(name: string): Promise<string | null> {
  if (!inApp) return `C:\\${name}`;
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<string | null>('choose_save', { name: name.replace(/[\\/:*?"<>|]/g, ' ') });
}
export async function openUrl(url: string) {
  if (!inApp) return void window.open(url, '_blank', 'noopener');
  const { invoke } = await import('@tauri-apps/api/core');
  await invoke('open_url', { url });
}
