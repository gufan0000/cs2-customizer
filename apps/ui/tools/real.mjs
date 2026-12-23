// 界面接真核心，把会写文件的操作真点一遍：先编译核心（cargo build --release -p fanpai-core）、npm run dev，再 node tools/real.mjs。
// 用单独的临时文件夹和测试模式，不出声、不开画面层，不碰正在用的软件。
import { execFileSync, spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { connect } from 'node:net';
import { tmpdir } from 'node:os';
import { extname, join } from 'node:path';
import { chromium } from 'playwright-core';

const id = randomBytes(16).toString('hex'), dir = mkdtempSync(join(tmpdir(), 'fanpai-real-'));
const session = execFileSync('powershell', ['-NoProfile', '-Command', '(Get-Process -Id $PID).SessionId']).toString().trim();
const pipe = `\\\\.\\pipe\\fanpai-core-${session}-test-${id}`;
const core = spawn('../../target/release/fanpai-core.exe', ['--background'], { env: { ...process.env, FANPAI_CORE_TEST: id, FANPAI_DATA_DIR: dir, LOCALAPPDATA: dir, FANPAI_CONFIG_DIR: join(dir, 'legacy') }, stdio: 'inherit' });
const wait = ms => new Promise(r => setTimeout(r, ms));

/** 开一条连接，先写一行 */
const open = async first => {
  for (let i = 0; ; i++) {
    try {
      return await new Promise((ok, no) => { const c = connect(pipe, () => { c.off('error', no); c.write(`${first}\n`); ok(c); }); c.once('error', no); });
    } catch (e) { if (i > 200) throw e; await wait(25); }
  }
};
const ask = async body => {
  const c = await open(body);
  let t = '';
  for await (const d of c) { t += d; if (t.endsWith('\n')) break; }
  c.destroy();
  const v = JSON.parse(t);
  if ('err' in v) throw v.err;
  return v.ok;
};

let picks = [], bad = 0;
const ok = (name, v, x = '') => { if (!v) bad++; console.log(v ? '过  ' : '不过', name, v ? '' : x); };
const err = [];
let b;
try {
  b = await chromium.launch({ channel: 'msedge', headless: true, args: ['--mute-audio'] });
  const cx = await b.newContext({ viewport: { width: 1280, height: 820 }, permissions: ['clipboard-read', 'clipboard-write'] });
  const p = await cx.newPage();
  p.setDefaultTimeout(8000);
  p.on('pageerror', e => err.push(e.message));
  p.on('console', m => m.type() === 'error' && err.push(m.text().slice(0, 300)));
  await p.exposeFunction('__core', async (cmd, a) => {
    try {
      if (cmd === 'call') return { ok: JSON.stringify(await ask(a.body)) };
      if (cmd === 'choose') return { ok: picks.splice(0) };
      if (cmd === 'choose_save') return { ok: join(dir, a.name) };
      return { ok: null };
    } catch (e) { return { err: String(e?.message ?? e) }; }
  });
  await p.addInitScript(() => {
    let n = 0;
    const cb = new Map();
    window.__push = payload => cb.get(window.__on)?.({ event: 'push', id: 1, payload });
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
      transformCallback: f => (cb.set(++n, f), n),
      async invoke(cmd, a) {
        if (cmd === 'plugin:event|listen') { if (a.event === 'push') window.__on = a.handler; return a.handler; }
        const r = await window.__core(cmd, a);
        if ('err' in r) throw r.err;
        return r.ok;
      },
    };
  });
  // 外壳替界面读素材
  await cx.route('http://fan.localhost/**', async r => {
    const [kind, name, file] = new URL(r.request().url()).pathname.slice(1).split('/').map(decodeURIComponent);
    try {
      const f = await ask(JSON.stringify(kind === 'icon' ? { cmd: 'iconFile', style: name, name: file } : { cmd: 'flashFile', name }));
      await r.fulfill({ body: readFileSync(f), contentType: { '.json': 'application/json', '.png': 'image/png' }[extname(f)] ?? 'image/jpeg', headers: { 'access-control-allow-origin': '*' } });
    } catch { await r.fulfill({ status: 404, headers: { 'access-control-allow-origin': '*' } }); }
  });
  const push = await open('{"cmd":"listen"}');
  let rest = '';
  push.on('data', d => { rest += d; const l = rest.split('\n'); rest = l.pop(); l.forEach(x => x && p.evaluate(x => window.__push(x), x).catch(() => {})); });
  push.on('error', () => {});

  const ev = (f, a) => p.evaluate(f, a), txt = q => p.textContent(q);
  const saved = async f => { for (let i = 0; i < 40; i++) { const h = await ask('{"cmd":"hello"}'); if (f(h.settings)) return true; await wait(100); } return false; };
  const go = async id => { await ev(id => __ui.go(id), id); await wait(200); };
  const said = async (t, q = '[role=status],.toast') => { try { await p.waitForFunction(([q, t]) => [...document.querySelectorAll(q)].some(e => e.textContent.includes(t)), [q, t], { timeout: 6000 }); return true; } catch { return false; } };

  // 素材
  const src = join(dir, 'src');
  mkdirSync(src);
  const wav = (n, hz) => { const len = 4800, w = Buffer.alloc(44 + len * 2); w.write('RIFF', 0); w.writeUInt32LE(36 + len * 2, 4); w.write('WAVEfmt ', 8); w.writeUInt32LE(16, 16); w.writeUInt16LE(1, 20); w.writeUInt16LE(1, 22); w.writeUInt32LE(48000, 24); w.writeUInt32LE(96000, 28); w.writeUInt16LE(2, 32); w.writeUInt16LE(16, 34); w.write('data', 36); w.writeUInt32LE(len * 2, 40); for (let i = 0; i < len; i++) w.writeInt16LE(Math.round(9000 * Math.sin(i * hz * 2 * Math.PI / 48000)), 44 + i * 2); const f = join(src, n); writeFileSync(f, w); return f; };
  const waves = [wav('一杀.wav', 440), wav('五杀.wav', 880), wav('headshot1.wav', 660)];

  await p.goto('http://127.0.0.1:5199/?dev');
  await p.waitForFunction(() => window.__ui?.fx?.ready);
  const png = join(src, '图.png');
  writeFileSync(png, Buffer.from((await ev(() => { const c = Object.assign(document.createElement('canvas'), { width: 80, height: 60 }), x = c.getContext('2d'); x.fillStyle = '#ff4d2e'; x.fillRect(10, 10, 60, 40); return c.toDataURL('image/png').split(',')[1]; })), 'base64'));

  ok('接上真核心', await ev(() => !!__ui.ui.links.source && !!__ui.ui.links.cable));
  await ev(() => { __ui.s.general.onboarded = true; });
  ok('改设置能存进核心', await saved(s => s.general.onboarded));

  await go('lib');
  await ev(f => __ui.own(f), waves);
  await p.fill('[aria-label=这一套的名字]', '实测');
  await p.click('.make .btn.go');
  ok('自己做声音：做好就用上', await saved(s => s.killSound.style === '实测' && s.killSound.on), await txt('body').then(t => t.slice(0, 200)));
  const made = join(dir, 'library/audio/kill_sounds/实测');
  ok('自己做声音：文件在素材库里', existsSync(made) && readdirSync(made, { recursive: true }).filter(f => /\.wav$/.test(f)).length === 3, existsSync(made) && readdirSync(made, { recursive: true }));

  await go('lib');
  await ev(f => __ui.own(f), waves);
  await p.fill('[aria-label=这一套的名字]', '实测');
  await p.click('.make .btn.go');
  ok('重名会说清楚', await said('', '.make [role=alert]') && (await txt('.make [role=alert]')).length > 4);
  console.log('     ', await txt('.make [role=alert]'));
  await ev(() => [...document.querySelectorAll('.make .lnk')].at(-1).click());

  // 图标：新做一套，再改时长、加一格、删一格
  await go('icon');
  if (!(await p.isVisible('[aria-label=新做的这一套叫什么]'))) for (const f of await p.$$('#main .fold[aria-expanded=false]')) await f.click();
  picks = [png];
  await p.fill('[aria-label=新做的这一套叫什么]', '红块');
  await p.click('text=选图开始做');
  ok('自己做图标：做好就用上', await saved(s => s.killIcon.style === '红块'));
  const icon = join(dir, 'library/kill_icons/红块');
  ok('自己做图标：文件在素材库里', existsSync(join(icon, '1.png')) && existsSync(join(icon, '1.json')));
  picks = [png];
  await p.click('.igs [aria-label^="五杀爆头"], .igs [aria-label^="五连杀爆头"]').catch(() => p.click('.igs button >> nth=9'));
  await p.click('.ig .btn.go');
  for (let i = 0; i < 40 && !existsSync(join(icon, '5hs.png')); i++) await wait(100);
  ok('给五杀爆头单独放一张', existsSync(join(icon, '5hs.png')), readdirSync(icon));
  await wait(400);
  // 图来自外壳的地址，页面里读不了像素，截下来再看
  const shot = (await (await p.$('.igs canvas[data-n="5"][data-h="1"]')).screenshot()).toString('base64');
  ok('界面上能看到这张图', await ev(async d => { const i = new Image(); i.src = 'data:image/png;base64,' + d; await i.decode(); const x = Object.assign(document.createElement('canvas'), { width: i.width, height: i.height }).getContext('2d'); x.drawImage(i, 0, 0); const q = x.getImageData(0, 0, i.width, i.height).data; let n = 0; for (let k = 0; k < q.length; k += 4) if (q[k] > 200 && q[k + 1] < 120) n++; return n > 100; }, shot));
  await p.click('.ig .bar .btn:text-is("删掉这格")');
  await p.click('.ig .bar .btn:text-is("真的删掉")');
  for (let i = 0; i < 40 && existsSync(join(icon, '5hs.png')); i++) await wait(100);
  ok('删掉一格，别的还在', !existsSync(join(icon, '5hs.png')) && existsSync(join(icon, '1.png')));

  // 素材库里改名、导出
  await go('lib');
  await p.fill('.lib input[type=search], #main input[type=search], #main input[type=text]', '实测').catch(() => {});
  await wait(200);
  await p.click('#main button[aria-label*="实测"][aria-expanded], #main .ic[aria-label*="实测"]').catch(async () => console.log('      找不到「⋯」', await p.$$eval('#main button', l => l.map(e => e.getAttribute('aria-label') || e.textContent).slice(0, 40))));
  await p.click('.smenu button:has-text("压缩包")');
  for (let i = 0; i < 40 && !existsSync(join(dir, '实测.zip')); i++) await wait(100);
  ok('存成压缩包', existsSync(join(dir, '实测.zip')) && readFileSync(join(dir, '实测.zip')).subarray(0, 2).toString() === 'PK');
  if (!(await p.isVisible('.smenu .txt'))) await p.click('#main .ic[aria-label*="实测"], #main button[aria-label*="实测"][aria-expanded]');
  await p.fill('.smenu .txt', '实测二');
  await p.click('.smenu .btn:text-is("改名")');
  ok('改名后设置跟着改', await saved(s => s.killSound.style === '实测二'));
  ok('改名后文件夹也改了', existsSync(join(dir, 'library/audio/kill_sounds/实测二')) && !existsSync(made));

  // 压缩包再装回来
  await ev(f => __ui.take([f]), join(dir, '实测.zip'));
  await p.waitForSelector('.rep');
  ok('导出的压缩包能再装上', existsSync(made), await txt('.rep'));

  // 准心分享码来回一趟
  await go('crosshair');
  await ev(() => { Object.assign(__ui.s.crosshair, { on: true, shape: 'cross', size: 11, gap: 3, thickness: 2 }); });
  await saved(s => s.crosshair.size === 11);
  await p.click('#main button:has-text("复制"):has-text("分享码"), #main button:has-text("分享码") >> nth=0').catch(() => {});
  let code = await ev(() => navigator.clipboard.readText());
  if (!code.startsWith('CSGO')) for (const x of await p.$$('#main button')) if (/分享|复制/.test(await x.textContent())) { await x.click(); await wait(200); code = await ev(() => navigator.clipboard.readText()); if (code.startsWith('CSGO')) break; }
  ok('准心能复制成分享码', code.startsWith('CSGO-'), code);
  await ev(() => { __ui.s.crosshair.size = 30; });
  await saved(s => s.crosshair.size === 30);
  for (const x of await p.$$('#main button')) if (/粘贴|贴/.test(await x.textContent())) { await x.click(); break; }
  ok('贴分享码能换回来', await saved(s => Math.abs(s.crosshair.size - 11) <= 1), await ev(() => __ui.s.crosshair.size));

  // 方案：存、改名、覆盖、换回
  await ev(() => { __ui.go('set'); __ui.ui.setTab = 'backup'; });
  await p.fill('form .txt.wide', '甲');
  await p.click('text=存下来');
  await p.click('.row .ic.sm');
  await p.fill('.smenu .txt', '乙');
  await p.click('.smenu .btn:text-is("改名")');
  await wait(300);
  const list = await ask('{"cmd":"snapshots"}');
  ok('方案改名存进核心', list.some(x => x.name === '乙') && !list.some(x => x.name === '甲'), list);

  // 没有画面层、没有瞄点图时，按钮要说人话，不能没反应
  await go('effects');
  await p.click('text=在桌面上真放一次');
  ok('画面放不出来会说原因', await said('显卡驱动'));

  await ev(() => { __ui.go('set'); __ui.ui.setTab = 'check'; });
  await wait(400);
  ok('检查问题打得开', (await txt('#main')).includes('最近发生的事'));
  ok('界面没有报错', !err.filter(e => !/404/.test(e)).length, err);
} catch (e) { bad++; console.log('不过 中断', e.message.slice(0, 600)); } finally {
  await b?.close();
  await ask('{"cmd":"quit"}').catch(() => core.kill());
  await new Promise(r => (core.exitCode !== null ? r() : core.once('exit', r)));
  rmSync(dir, { recursive: true, force: true });
}
console.log(bad ? `${bad} 项不过` : '全过');
process.exitCode = bad ? 1 : 0;
