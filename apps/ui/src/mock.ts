// 假核心，只在普通浏览器里开发界面时用，不会打进正式包的主流程。
// 声音放 public/local 里的试听文件；没有就不出声。
import { emit } from './core';
import { DEFAULTS } from './defaults';
import type { Call } from './gen/Call';
import type { NowPlaying } from './gen/NowPlaying';
import type { UpdateInfo } from './gen/UpdateInfo';
import type { Library } from './gen/Library';
import type { Pack } from './gen/Pack';
import type { Settings } from './gen/Settings';
import type { Snapshot } from './gen/Snapshot';

const PACKS = ['21冠军', 'CF', '塑水', '流脓', '莲华'];
const p = (kind: Pack['kind'], name: string, o: Partial<Pack> = {}): Pack => ({ kind, name, weapon: null, levels: [], headshot: false, files: 5, cues: [], ...o });
const library: Library = {
  sounds: [...PACKS.map(n => p('kill', n, { levels: [1, 2, 3, 4, 5], headshot: true })), p('voice', '飞虎队', { levels: [1, 2, 3, 4, 5] }), ...PACKS.slice(0, 3).flatMap(n => ['ak47', 'awp', 'deagle'].map(w => p('gun', n, { weapon: w }))), p('switch', '金属'), p('reload', '机械'), p('death', '叹气'), p('grenade', '扔雷'), p('cue', '号角', { cues: ['roundWin', 'roundLose', 'mvp'] }), p('cue', '警报', { cues: ['bombPlanted', 'lowHealth'] }), p('flash', '耳鸣')],
  icons: ['默认'],
  flashImages: ['猫'],
};
let rev = 1, port: AudioContext | null = null;
const q = new URLSearchParams(location.search);
const read = (): Settings => { try { const t = localStorage.getItem('mock'); if (t) return JSON.parse(t); } catch { /* 没有就用默认 */ } const d = structuredClone(DEFAULTS) as Settings & { hudRule?: unknown }; delete d.hudRule; d.magnifier.weapons = ['ak47', 'm4a1', 'deagle']; d.music.playlists = [{ name: '默认', songs: [{ title: '潮汐预备', artist: '示例', path: 'a.mp3', seconds: 192 }] }]; return d; };
let settings = read();
let snaps: { info: Snapshot; body: string }[] = [];
const snap = (name: string, auto: boolean) => { const info = { id: String(Date.now() + Math.random()), name, at: Math.floor(Date.now() / 1000), auto }; snaps.unshift({ info, body: JSON.stringify(settings) }); return info; };
const put = (s: Settings) => { settings = s; rev++; localStorage.setItem('mock', JSON.stringify(s)); };
const url = (style: string, level: number) => `local/s${Math.max(0, PACKS.indexOf(style))}-${Math.min(5, Math.max(1, level))}.mp3`;
async function sound(style: string, level: number, gain: number) {
  port ??= new AudioContext();
  if (port.state === 'suspended') await port.resume();
  const b = await port.decodeAudioData(await (await fetch(url(style, level))).arrayBuffer()), n = port.createBufferSource(), g = port.createGain();
  n.buffer = b; g.gain.value = gain ** 1.6; n.connect(g).connect(port.destination); n.start();
}
async function peaks(style: string, levels: number[]) {
  return Promise.all(levels.map(async lv => {
    try {
      const c = (await new OfflineAudioContext(1, 1, 44100).decodeAudioData(await (await fetch(url(style, lv))).arrayBuffer())).getChannelData(0), N = 90, st = Math.floor(c.length / N), o: number[] = [];
      for (let i = 0; i < N; i++) { let m = 0; for (let j = i * st; j < (i + 1) * st; j += 6) m = Math.max(m, Math.abs(c[j])); o.push(m); }
      const mx = Math.max(0.01, ...o);
      return o.map(v => Math.round((v / mx) * 255));
    } catch { return []; }
  }));
}
export const log: Call[] = [];
let stop = false;
let playing: NowPlaying | null = null;
let newer: UpdateInfo = { version: q.has('newer') ? '3.1.0' : null, notes: q.has('newer') ? ['击杀图标支持短视频', '修好了换图后准心偶尔不见'] : [], must: false, canGet: true, page: null, step: { type: q.has('newer') ? 'ready' : 'idle' } };
export async function call(c: Call): Promise<unknown> {
  log.push(c);
  switch (c.cmd) {
    case 'hello': return { name: q.has('open') ? 'CS2 Customizer' : '帆派助手', version: '开发预览', songSites: q.has('open') ? [] : ['网易云', '酷狗', 'B 站'], sampleSong: q.has('open') ? null : 'https://sample', links: q.has('open') ? { source: 'https://example.com' } : { site: 'https://example.com', community: 'https://example.com', qq: '123456789', video: 'https://example.com', source: 'https://example.com', rescue: 'https://example.com' }, rev, settings: structuredClone(settings), imported: q.has('imported') ? { settings: 214, kept: [], notes: ['「死亡音效」原来那套素材不见了，先换成不出声'] } : null, status: { game: { connected: !q.has('off'), map: null, mode: null, phase: 'none', round: 0, team: null, alive: true, spectating: false, health: 100, weapon: null, weaponClass: null, streak: 0, bombPlanted: false, inMenu: true }, gameRunning: true, gameDir: q.has('nogame') ? null : 'D:\\Steam\\steamapps\\common\\Counter-Strike Global Offensive', gameFilesOk: true, gameNeedsRestart: false, exclusiveFullscreen: q.has('full'), outputDevice: '耳机', gsiPort: 3000 } };
    case 'setSettings': if (c.base !== rev) throw '设置刚在别处改过，已经换成最新的'; put(structuredClone(c.settings)); return rev;
    case 'library': return library;
    case 'preview': { const w = c.what; if (w.type === 'kill') { if (settings.killSound.on && settings.killSound.style) void sound(settings.killSound.style, w.streak, settings.volume.master * settings.volume.killSound).catch(() => {}); } else if (w.type === 'sound') void sound(w.style, w.level, settings.volume.master).catch(() => {}); return null; }
    case 'peaks': return peaks(c.style, [1, 2, 3, 4, 5]);
    case 'import': return { done: ['击杀音效：塑水'], skipped: ['说明.txt：不是声音也不是图片'], styles: [{ shelf: { type: 'sound', kind: 'kill' }, name: '塑水', weapons: [] }, { shelf: { type: 'icon' }, name: '默认', weapons: [] }], loose: [] };
    case 'makeStyle': library.sounds.push(p(c.make.kind, c.make.name, { weapon: c.make.weapon, levels: c.make.files.flatMap(f => f.level ?? []), cues: c.make.files.flatMap(f => f.cue ?? []) })); return { shelf: { type: 'sound', kind: c.make.kind }, name: c.make.name, weapons: c.make.weapon ? [c.make.weapon] : [] };
    case 'iconInfo': return [1, 2, 3, 4, 5].map(level => ({ slot: { level, headshot: false }, frames: 40, ms: 2000 }));
    case 'renameSnapshot': { const x = snaps.find(y => y.info.id === c.id); if (x) x.info.name = c.name; return null; }
    case 'snapshots': return snaps.map(x => x.info);
    case 'takeSnapshot': return snap(c.name, false);
    case 'restoreSnapshot': { const x = snaps.find(y => y.info.id === c.id); if (!x) throw '这一份不见了'; snap('恢复之前', true); put(JSON.parse(x.body)); emit({ type: 'settings', rev, settings: structuredClone(settings) }); return rev; }
    case 'deleteSnapshot': snaps = snaps.filter(x => x.info.id !== c.id); return null;
    case 'diagnose': return { checks: q.has('broken') ? [{ id: 'files', ok: false, now: '放在游戏里的文件不见了，所以收不到游戏数据。' }] : [{ id: 'files', ok: true, now: '' }] };
    case 'recent': return [{ at: Date.now() - 5000, what: '双杀（AK-47）', result: '放了「塑水」', played: true }, { at: Date.now() - 9000, what: '一杀（AWP）', result: '没放：总音量是 0', played: false }];
    case 'readCrosshair': if (!c.code.startsWith('CSGO-')) throw '剪贴板里不是准心分享码。先在游戏或网页上复制，再点这里'; return { crosshair: { ...settings.crosshair, size: 6, gap: 2, color: '#43e8ff' }, notes: ['码里的准心会跟着后坐力动，这里画出来是不动的。'] };
    case 'shareCrosshair': return 'CSGO-AAAAA-AAAAA-AAAAA-AAAAA-AAAAA';
    case 'microphones': return ['麦克风（USB 声卡）'];
    case 'importKit': return snap('朋友的方案', false);
    case 'importCrosshair': return { ...settings.crosshair, color: '#43e8ff' };
    case 'updateInfo': return newer;
    case 'update': { const step = (s: UpdateInfo['step']) => { newer = { ...newer, step: s }; emit({ type: 'update', info: newer }); }; if (c.act === 'check') { step({ type: 'checking' }); setTimeout(() => step({ type: newer.version ? 'ready' : 'idle' }), 500); } else if (c.act === 'get') for (let i = 0; i <= 4; i++) setTimeout(() => step(i < 4 ? { type: 'getting', percent: i * 25 } : { type: 'got' }), i * 150); return null; }
    case 'nowPlaying': return playing;
    case 'music': { const l = settings.music.playlists[0]?.songs ?? [], a = c.act, i = a.type === 'play' ? a.index ?? playing?.index ?? 0 : a.type === 'next' ? ((playing?.index ?? 0) + 1) % l.length : a.type === 'prev' ? ((playing?.index ?? 0) + l.length - 1) % l.length : playing?.index ?? 0; playing = l[i] ? { index: i, title: l[i].title, artist: l[i].artist, playing: a.type !== 'pause', atMs: a.type === 'seek' ? a.ms : 0, totalMs: (l[i].seconds || 200) * 1000 } : null; emit({ type: 'music', now: playing }); return null; }
    case 'readSongs': return c.paths.map(path => ({ title: path, artist: '', path, seconds: 180 }));
    case 'fetchSong': { stop = false; for (let i = 0; i <= 100; i += 4) { if (stop) throw '已经停下了'; emit({ type: 'fetching', percent: i }); await new Promise(r => setTimeout(r, 90)); } if (!/https?:/.test(c.text)) throw '没认出歌的链接。在音乐软件里点「分享 › 复制链接」，再粘贴过来'; return { title: '下载来的歌', artist: '某某', path: 'C:\\歌.mp3', seconds: 215 }; }
    case 'aimPlaces': return q.has('noaim') ? [] : [{ map: 'de_mirage', spots: 12 }, { map: 'de_inferno', spots: 5 }];
    case 'stopFetch': stop = true; return null;
    case 'board': return { cable: !q.has('nocable'), microphone: '麦克风（USB 声卡）', talking: false };
    default: return null;
  }
}
