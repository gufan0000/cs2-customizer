// 真点一遍主要操作：先 npm run dev，再 node tools/check.mjs <new|edit|own|reach|contrast|perf>。无窗口、静音。
// new=新手路径和搜索，edit=修改与撤销，own=自己做素材、摆位置、方案，reach=好不好找、纯键盘，contrast=看不看得清，perf=静止时重画多少（单独跑，别和别的一起）
import { chromium } from 'playwright-core';

const group = process.argv[2];
const b = await chromium.launch({ channel: 'msedge', headless: true, args: ['--mute-audio', '--use-angle=d3d11', '--enable-gpu', '--ignore-gpu-blocklist'] });
const p = await b.newPage({ viewport: { width: 1280, height: 820 } });
p.setDefaultTimeout(6000);
const err = [];
p.on('pageerror', e => err.push(e.message));
p.on('console', m => m.type() === 'error' && err.push(m.text().slice(0, 300)));

let bad = 0;
const ok = (name, v, x = '') => {
  if (!v) bad++;
  console.log(v ? '过  ' : '不过', name, v ? '' : x);
};
const ev = (f, a) => p.evaluate(f, a);
const txt = q => p.textContent(q);
const wait = ms => p.waitForTimeout(ms);
const load = async (query = '') => {
  await p.goto(`http://127.0.0.1:5199/?dev${query}`);
  await p.waitForFunction(() => window.__ui?.fx?.ready);
};
const nav = n => p.click(`#nav button:has-text("${n}")`);
const fn = n => p.click(`#dir .it button:text-is("${n}")`);
const sw = n => `#dir [role=switch][aria-label="${n}"]`;
const fix = () => p.click('#dlg .btn.big');
const find = async q => {
  await p.fill('#find', q);
  return p.$$eval('#hits b', l => l.map(e => e.textContent));
};
const closeHelp = () => p.click('#dlg .x');

await load();
if (group !== 'new') {
  await ev(() => {
    __ui.s.general.onboarded = true;
    __ui.kit('hot');
    __ui.go('home');
  });
  await wait(400);
}

const GROUPS = {
  async own() {
    const S = f => ev(f);
    const go = async id => { await ev(id => __ui.go(id), id); await wait(250); };
    await go('lib');
    await ev(() => __ui.own(['C:/a/三杀.wav', 'C:/a/1.mp3', 'C:/a/headshot5.mp3']));
    await wait(200);
    ok('自己做一套：档位先猜好', (await p.$$eval('.mf select', l => l.map(e => e.value).join())) === '3,1,5h');
    await p.click('.make .btn.go');
    ok('没起名字会说一声', (await txt('.make [role=alert]')).includes('起个名字'));
    await p.fill('[aria-label=这一套的名字]', '我的五杀');
    await p.click('.make .btn.go');
    await wait(300);
    ok('做好就用上', await S(() => __ui.s.killSound.style === '我的五杀' && !document.querySelector('.make')));

    await ev(() => __ui.take(['C:/a.zip']));
    await wait(300);
    await p.click('text=全部用上');
    ok('装完全部用上', await S(() => __ui.s.killSound.style === '塑水' && __ui.s.killIcon.style === '默认'));
    await p.click('text=装错了，删掉刚装的');
    ok('删刚装的要再点一次', await p.isVisible('text=真的删掉'));
    await p.click('text=真的删掉');
    await wait(300);
    ok('删完收起结果', !(await p.isVisible('.rep')));

    await go('icon');
    const box = await (await p.$('.place')).boundingBox();
    await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await p.mouse.down();
    await p.mouse.move(box.x + box.width * 0.25, box.y + box.height * 0.75, { steps: 4 });
    await p.mouse.up();
    ok('拖小屏幕摆图标', await S(() => { const l = __ui.s.killIcon.perStyle[__ui.s.killIcon.style] ?? __ui.s.killIcon.look; return Math.abs(l.x + 480) < 12 && Math.abs(l.y - 270) < 12; }));
    await p.click('.fold:has-text("更多调整")');
    await p.click('text=大小和位置改回默认');
    ok('位置改回默认', await S(() => { const l = __ui.s.killIcon.perStyle[__ui.s.killIcon.style] ?? __ui.s.killIcon.look; return l.x === 0 && l.y === 130 && l.scale === 1; }));

    await go('cues');
    await ev(() => { __ui.s.cues.styles.roundWin = '号角'; });
    await p.click('[role=switch][aria-label="回合"]');
    ok('一组提示能单独关，选好的还在', await S(() => __ui.s.cues.off.includes('round') && __ui.s.cues.styles.roundWin === '号角'));

    await go('hud');
    const before = await S(() => JSON.stringify(__ui.s.hud.rules));
    for (const n of ['干净', '热闹', '只管击杀', '只看局势']) {
      await p.click(`.look .btn:text-is("${n}")`);
      await wait(60);
      ok(`血量变色「${n}」选中`, (await p.getAttribute(`.look .btn:text-is("${n}")`, 'aria-pressed')) === 'true');
    }
    await p.click('.look .btn:text-is("标准")');
    ok('换回标准和原来一样', (await S(() => JSON.stringify(__ui.s.hud.rules.filter(r => r.on)))) === JSON.stringify(JSON.parse(before).filter(r => r.on)));

    await ev(() => { __ui.s.viewmodel.presets = []; __ui.s.viewmodel.on = false; __ui.s.magnifier.weapons = []; __ui.s.magnifier.on = false; });
    await p.click(sw('持枪位置'));
    await p.click(sw('右键放大'));
    ok('打开就能用：有位置、有枪', await S(() => __ui.s.viewmodel.presets.length === 3 && __ui.s.viewmodel.cycleKey === 'capslock' && __ui.s.magnifier.weapons.includes('ak47') && !__ui.s.magnifier.weapons.includes('knife')));

    await go('crosshair');
    await ev(() => { __ui.s.crosshair.shape = 'custom'; __ui.s.crosshair.custom = []; });
    await wait(150);
    await p.click('.draw rect >> nth=435');
    ok('画板 30 格', await S(() => __ui.s.crosshair.custom.length === 30 && __ui.s.crosshair.custom.join('').includes('1')));

    await ev(() => { __ui.go('set'); __ui.ui.setTab = 'backup'; });
    await p.fill('form .txt.wide', '甲');
    await p.click('text=存下来');
    await p.click('.row .ic.sm');
    await p.fill('.smenu .txt', '乙');
    await p.click('.smenu .btn:text-is("改名")');
    await wait(200);
    ok('方案能改名', (await txt('.pane.list .row')).includes('乙'));
  },
  async new() {
    ok('第一次打开先进引导', (await txt('.guide h1')) === '先连上 CS2');
    await p.click('.guide .go');
    await p.click('.guide .kit:nth-child(2)');
    await wait(150);
    ok('选整套：特效、音效一起换', await ev(() => __ui.s.effects.preset === 'blueStorm' && __ui.s.killSound.style === '莲华'));
    ok('打开的声音都有选好的素材', await ev(() => !!__ui.s.gunSound.style && !!__ui.s.switchSound.style && !!__ui.s.cues.death));
    ok('按钮写出选中的名字', (await txt('.guide .go')).includes('赛博风暴'));
    await p.click('.guide .go');
    ok('第三步写了无边框窗口化', (await txt('.todo')).includes('无边框窗口化'));
    await p.click('.guide .go');
    ok('回到总览且保留选择', (await txt('.home h1')) === '赛博风暴');
    await wait(500);
    await load();
    ok('第二次打开不再引导', await p.isVisible('.home'));

    await p.click('.live');
    await p.click('.asks button:text-is("没声音")');
    ok('没声音：设置正常时给游戏外的办法', (await txt('#dlg')).includes('都正常'));
    await closeHelp();
    await ev(() => { __ui.s.volume.master = 0; });
    await p.click('.live');
    await p.click('.asks button:text-is("没声音")');
    ok('没声音：认出音量是 0', (await txt('#dlg')).includes('调到 0'));
    await fix();
    ok('一键修好', await ev(() => __ui.s.volume.master === 0.6 && !document.querySelector('#dlg')));
    await p.click(sw('准心'));
    await p.click('.live');
    await p.click('.asks button:text-is("准心不见了")');
    await fix();
    ok('准心关着：一键打开', await ev(() => __ui.s.crosshair.on));

    const WANT = { 没声音: '没声音', 没反应: '帮我查问题', 游戏里看不到特效: '没特效', 准星: '准心', 声音太大: '总音量', 烟雾弹: '道具瞄点', 刺眼: '闪光弹变色', 换子弹: '切枪换弹声', 放大镜: '右键放大', 还原: '备份和恢复', 热键: '快捷键', 左手: '持枪位置', 杀人声音: '击杀音效', 抖音: '阵亡后刷视频', 麦克风: '你的麦克风', 自启: '开机启动', 掉帧: '游戏变卡', 死斗模式: '死斗怎么算连杀' };
    for (const [q, w] of Object.entries(WANT)) {
      const t = await find(q);
      ok(`搜「${q}」第一条对`, t[0] === w, t.slice(0, 3).join('、'));
    }
    await find('放大镜');
    await p.press('#find', 'Enter');
    ok('回车直达', (await txt('#main h1')) === '右键放大');
    await find('zzzz');
    ok('搜不到时给提示', (await txt('#hits')).includes('换个说法'));
    await p.press('#find', 'Escape');
    await nav('设置');
    await p.click('#main button:text-is("开始")');
    ok('设置里能重走引导', await p.isVisible('.guide'));

    await load('&imported');
    await ev(() => { __ui.go('guide'); });
    ok('搬家后说清搬了多少、哪里变了', /214/.test(await txt('.guide')) && (await txt('.guide')).includes('死亡音效'));
    await load('&nogame');
    await ev(() => { __ui.go('guide'); });
    ok('找不到游戏时让用户自己选', (await txt('.guide .go')) === '选 CS2 文件夹');
    await load('&broken');
    await ev(() => { __ui.s.general.onboarded = true; __ui.go('home'); });
    await p.click('.live');
    ok('文件坏了：打开排查就看到修复按钮', await p.isVisible('#dlg button:text-is("帮我重新装好")'));
  },

  async edit() {
    // 名字不同的一系列枪声：一张卡，各枪各配各的
    await ev(() => {
      const f = (name, weapon, files = 1) => ({ kind: 'gun', name, weapon, levels: [], headshot: false, files, cues: [] });
      __ui.keep = [...__ui.lib.sounds];
      __ui.lib.sounds.push(f('离子AK', 'ak47', 7), f('离子AK', 'm4a1'), f('离子战神', 'negev'), f('离子大狙', 'awp'), f('离子大狙2', 'awp'));
      __ui.status.troubles = ['duck'];
      __ui.go('gun');
    });
    await wait(150);
    const card = p.locator('.packs button', { hasText: '离子 系列 · 4 把枪' });
    ok('一系列只占一张卡', (await card.count()) === 1 && !(await p.$$eval('.packs b', l => l.some(e => e.textContent === '离子大狙'))));
    await card.click();
    ok('各枪配上自己那一个', await ev(() => { const g = __ui.s.gunSound; return g.style === '离子AK' && g.perWeapon.negev === '离子战神' && g.perWeapon.awp === '离子大狙' && !('ak47' in g.perWeapon); }));
    ok('选中后卡片点亮', (await card.getAttribute('aria-pressed')) === 'true');
    ok('超过 5 个取样会说明', (await txt('.wrap')).includes('有 7 个声音'));
    ok('压不住原声会说出来', (await txt('[role=alert]')).includes('压不下去'));
    if (process.argv[3]) await p.screenshot({ path: process.argv[3] });
    await p.click('.packs .mutep');
    ok('换回原声不留尾巴', await ev(() => __ui.s.gunSound.style === null && !Object.values(__ui.s.gunSound.perWeapon).some(n => n?.startsWith('离子'))));
    await p.keyboard.press('Control+z');
    await p.keyboard.press('Control+z');
    await ev(() => { __ui.lib.sounds.splice(0, 999, ...__ui.keep); __ui.status.troubles = []; __ui.go('swap'); });
    await wait(150);
    await p.click('.gun:text-is("烟雾弹")');
    ok('雷能单独设切枪声', (await txt('.now b')) === '烟雾弹');
    await ev(() => __ui.go('home'));
    await wait(150);
    await p.keyboard.press('4');
    await wait(80);
    ok('按 4 出四杀', await ev(() => __ui.stage.shout === '四杀' && __ui.fx.em?.n === 4));
    await nav('设置');
    ok('切页后不留残影', await ev(() => !__ui.stage.show));
    await nav('总览');
    await p.click('.home .kit:nth-child(3)');
    await wait(80);
    ok('换整套', (await txt('.home h1')) === '专心上分');
    await p.keyboard.press('Control+z');
    await wait(80);
    ok('Ctrl+Z 撤销整套', (await txt('.home h1')) === '热血连杀');
    await p.click('.pickbar button:nth-child(2)');
    await p.click('.efs .ef:nth-child(5)');
    ok('只换特效后变成我的搭配', (await txt('.home h1')) === '我的搭配' && await ev(() => __ui.s.killSound.style === '塑水'));
    await p.click(sw('击杀图标'));
    ok('功能表关掉图标', await ev(() => !__ui.s.killIcon.on));
    await p.click('#undo');
    await wait(80);
    ok('撤销按钮把图标打开', await ev(() => __ui.s.killIcon.on));

    await fn('击杀音效');
    await p.click('.packs button:nth-child(2)');
    ok('默认改所有枪', await ev(() => __ui.s.killSound.style === 'CF'));
    await p.click('.gun:text-is("AWP")');
    await p.click('.packs button:nth-child(1)');
    ok('单独改一把', await ev(() => __ui.s.killSound.perWeapon.awp === '21冠军' && __ui.s.killSound.style === 'CF'));
    await p.click('button:text-is("一次选多把")');
    await p.click('.gun:has-text("M4A4")');
    await p.click('.gun:has-text("AUG")');
    await p.click('.packs button:nth-child(3)');
    ok('不按 Ctrl 也能多选', await ev(() => ['awp', 'm4a1', 'aug'].every(k => __ui.s.killSound.perWeapon[k] === '塑水')));
    await p.click('button:text-is("改回和所有枪一样")');
    ok('改回和所有枪一样', await ev(() => !Object.keys(__ui.s.killSound.perWeapon).length));

    await fn('准心');
    await p.click('.crs button:nth-child(6)');
    ok('一点换成圆环准心', await ev(() => __ui.s.crosshair.shape === 'circle'));
    ok('复杂项默认收起', !(await p.isVisible('text=粗细')));
    await p.click('.fold:text-is("更多调整")');
    ok('展开后能细调', await p.isVisible('text=粗细'));
    await p.click('button:text-is("这一项恢复默认")');
    await wait(80);
    ok('这一项恢复默认', await ev(() => __ui.s.crosshair.shape === 'cross' && __ui.s.crosshair.gap === 4));
    await fn('屏幕特效');
    await p.click('button:text-is("轻一点")');
    ok('特效强度调轻', await ev(() => __ui.s.effects.strength === 0.55));
    await fn('闪光弹变色');
    await p.click('button:text-is("被闪一次试试")');
    await wait(120);
    ok('闪光', await ev(() => __ui.fx.flash > 0.4));

    await fn('换掉枪声');
    ok('关掉再打开，原来的选择还在', await (async () => {
      const was = await ev(() => __ui.s.gunSound.style);
      await p.click(sw('换掉枪声'));
      await p.click(sw('换掉枪声'));
      return was && was === await ev(() => __ui.s.gunSound.style);
    })());
    await nav('设置');
    await p.click('[role=tab]:text-is("备份和恢复")');
    await p.fill('#main input.txt', '上分用');
    await p.click('button:text-is("存下来")');
    await p.waitForSelector('#main :text-is("上分用")');
    const before = await ev(() => JSON.stringify(__ui.s.effects));
    await p.click('button:text-is("恢复默认")');
    ok('全部恢复默认', await ev(b => JSON.stringify(__ui.s.effects) !== b, before));
    await p.click('#toast button');
    await wait(80);
    ok('恢复默认也能撤销', await ev(b => JSON.stringify(__ui.s.effects) === b, before));
    await wait(600);
    const now = await ev(() => JSON.stringify(__ui.s));
    await load();
    ok('改的东西都存下来了', await ev(n => { const srt = v => v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1)).map(([k, x]) => [k, srt(x)])) : v; return JSON.stringify(srt(JSON.parse(n))) === JSON.stringify(srt(JSON.parse(JSON.stringify(__ui.s)))); }, now));
  },

  async reach() {
    const names = await p.$$eval('#dir .it button:first-child', l => l.map(e => e.textContent));
    const pos = {};
    const miss = [];
    const moved = [];
    const title = [];
    for (const from of ['总览', '素材库', '设置', ...names]) {
      if (names.includes(from)) {
        await fn(from);
        if ((await txt('#main h1')) !== from) title.push(from);
      } else await nav(from);
      const at = await p.$$eval('#dir .it button:first-child', l => l.map(e => {
        const r = e.getBoundingClientRect();
        return [e.textContent, Math.round(r.x), Math.round(r.y), r.bottom <= innerHeight && r.height >= 30 && document.elementFromPoint(r.x + 20, r.y + r.height / 2) === e];
      }));
      for (const [n, x, y, see] of at) {
        if (!see) miss.push(`${from}>${n}`);
        pos[n] ??= `${x},${y}`;
        if (pos[n] !== `${x},${y}`) moved.push(`${from}>${n}`);
      }
      if (at.length !== 16) miss.push(`${from}只有${at.length}`);
    }
    ok(`${names.length} 个功能，任何页面都看得见、点一下就到`, !miss.length, miss.slice(0, 4));
    ok('功能表每页位置不变', !moved.length, moved.slice(0, 4));
    ok('点进去的标题和表里同名', !title.length, title);

    await fn('准心');
    const was = await ev(() => __ui.s.crosshair.on);
    await p.click('#main .hd [role=switch]');
    ok('页内开关和功能表同步', (await p.getAttribute(sw('准心'), 'aria-checked')) === String(!was));
    await p.click(sw('准心'));
    await nav('总览');
    await p.focus('#dir .it button:text-is("击杀音效")');
    for (const k of ['ArrowDown', 'ArrowDown', 'Enter']) await p.keyboard.press(k);
    ok('键盘：上下键选、回车进、焦点不丢', (await txt('#main h1')) === '换掉枪声' && await ev(() => document.activeElement?.textContent === '换掉枪声'));
    await p.keyboard.press('/');
    ok('按 / 到搜索，空着也给例子', await ev(() => document.activeElement.id === 'find' && document.querySelectorAll('#hits button').length === 5));
    await p.keyboard.press('Escape');
    await fn('准心');
    await p.focus('.crs button:nth-child(3)');
    await p.keyboard.press('Enter');
    ok('键盘改完，焦点还在原处', await ev(() => document.activeElement === document.querySelectorAll('.crs button')[2]));
    await nav('总览');
    await p.click('.all');
    await wait(700);
    ok('五连杀时界面退场', await ev(() => +getComputedStyle(document.querySelector('#dir')).opacity < 0.05));
    await p.keyboard.press('Escape');
    await wait(500);
    ok('按 Esc 马上回来', await ev(() => +getComputedStyle(document.querySelector('#dir')).opacity > 0.9));
    await wait(3000);
    await ev(() => { __ui.s.general.bigText = true; });
    await wait(80);
    ok('大字号时功能表也放得下', await ev(() => { const d = document.querySelector('#dir'); return d.scrollHeight - d.clientHeight < 2; }));
    await ev(() => { __ui.s.general.bigText = false; });

    // 每一页：按钮、开关、滑块都要有名字，读屏和键盘才用得了
    const noname = [];
    for (const n of names) {
      await fn(n);
      for (const f of await p.$$('#main .fold[aria-expanded=false]')) await f.click();
      noname.push(...await p.$$eval('#main button,#main input,#main select', (l, n) => l.filter(e => !(e.getAttribute('aria-label') || e.textContent.trim() || e.labels?.length)).map(e => `${n}:${e.className || e.type}`), n));
    }
    ok('每个控件都有名字', !noname.length, noname.slice(0, 6));

    // 展开所有折叠以后：图标不被压扁，开关紧跟标题，大字号时设置栏不伸出窗口
    await fn('击杀图标');
    for (const f of await p.$$('#main .fold[aria-expanded=false]')) await f.click();
    ok('图标缩略图完整', await ev(() => { const g = document.querySelector('.icons'); return g.clientHeight >= Math.min(g.scrollHeight, 320); }));
    const gap = [];
    for (const n of ['击杀音效', '击杀语音', '切枪换弹声', '阵亡后放歌']) {
      await fn(n);
      gap.push(await ev(() => Math.round(document.querySelector('.hd .sw').getBoundingClientRect().x - document.querySelector('.hd h1').getBoundingClientRect().right)));
    }
    ok('每页开关离标题一样远', new Set(gap).size === 1, gap);
    await ev(() => { __ui.s.general.bigText = true; });
    await fn('血量变色');
    await wait(80);
    ok('大字号时设置栏不出窗口', await ev(() => document.querySelector('.look .pane').getBoundingClientRect().bottom <= innerHeight));
    await ev(() => { __ui.s.general.bigText = false; });

    // 装了很多套：能按名字找，选中的看得见；素材没了要直说
    await ev(() => {
      __ui.keep = [...__ui.lib.sounds];
      __ui.lib.sounds.push(...Array.from({ length: 60 }, (_, i) => ({ ...__ui.lib.sounds[0], name: `第${i}套` })));
      __ui.s.killSound.style = '第50套';
    });
    await fn('击杀语音');
    await fn('击杀音效');
    await wait(80);
    ok('选中的那套滚到看得见的地方', await ev(() => { const b = document.querySelector('.packs').getBoundingClientRect(), e = document.querySelector('.packs [aria-pressed=true]').getBoundingClientRect(); return e.top >= b.top && e.bottom <= b.bottom; }));
    await p.fill('[aria-label="按名字找素材"]', '第3');
    ok('按名字找', (await p.$$('.packs button')).length === 12);
    await ev(() => { __ui.lib.sounds.splice(0, 999, ...__ui.keep); });
    await wait(80);
    ok('素材没了会直说', (await txt('.wrap')).includes('「第50套」的素材不见了'));

  },

  async contrast() {
    // 对比度：文字藏起来拍背景，取文字框里最不利的一成来算
    const low = [];
    let n = 0;
    for (const go of [() => nav('总览'), () => fn('击杀音效'), () => fn('屏幕特效'), () => fn('准心'), () => fn('血量变色'), () => fn('阵亡后放歌'), () => nav('素材库'), () => nav('设置')]) {
      await go();
      await wait(900);
      const els = await ev(() => {
        const o = [];
        for (const e of document.querySelectorAll('#top *,#dir *,#main *,#hud *')) {
          const t = [...e.childNodes].filter(n => n.nodeType === 3 && n.data.trim());
          if (!t.length || e.closest('[disabled],svg,option') || !e.checkVisibility()) continue;
          const g = document.createRange();
          g.selectNodeContents(t[0]);
          const r = g.getBoundingClientRect();
          if (r.width < 4 || r.y < 0 || r.bottom > innerHeight || r.right > innerWidth) continue;
          const c = getComputedStyle(e);
          o.push({ t: t[0].data.trim().slice(0, 12), c: c.color, big: parseFloat(c.fontSize) >= 24, r: [r.x, r.y, r.width, r.height] });
        }
        return o;
      });
      n += els.length;
      const st = await p.addStyleTag({ content: '*{color:transparent!important;text-shadow:none!important}' });
      const png = (await p.screenshot()).toString('base64');
      await st.evaluate(e => e.remove());
      low.push(...await ev(async ([els, png]) => {
        const im = new Image();
        im.src = `data:image/png;base64,${png}`;
        await im.decode();
        const c = document.createElement('canvas');
        c.width = im.width;
        c.height = im.height;
        const x = c.getContext('2d');
        x.drawImage(im, 0, 0);
        const f = v => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
        const lum = (r, g, b) => 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
        return els.map(e => {
          const [r, g, b, a = 1] = e.c.match(/[\d.]+/g).map(Number);
          const d = x.getImageData(...e.r.map(Math.round)).data;
          const L = [];
          for (let i = 0; i < d.length; i += 16) L.push(lum(d[i], d[i + 1], d[i + 2]));
          L.sort((p, q) => p - q);
          const T = lum(r, g, b);
          const B = T > 0.3 ? L[Math.floor(L.length * 0.9)] : L[Math.floor(L.length * 0.1)];
          const Tm = T * a + B * (1 - a);
          return [e.t, +((Math.max(Tm, B) + 0.05) / (Math.min(Tm, B) + 0.05)).toFixed(1), e.big ? 3 : 4.5];
        }).filter(v => v[1] < v[2]);
      }, [els, png]));
    }
    ok(`平时 ${n} 处文字对比度达标`, n > 200 && !low.length, JSON.stringify(low.slice(0, 12)));
  },

  async perf() {
    const m = await ev(async () => {
      const f = __ui.fx;
      const d0 = f.draw.bind(f);
      let n = 0;
      f.draw = t => { d0(t); n++; };
      const w = ms => new Promise(r => setTimeout(r, ms));
      const run = async (go, ms) => {
        n = 0;
        go();
        const s = performance.now();
        await w(ms);
        return Math.round((n / (performance.now() - s)) * 1000);
      };
      const five = await run(() => __ui.kill(5, { quiet: true, force: 'both' }), 1500);
      await w(2600);
      const idle = await run(() => {}, 1500);
      __ui.go('set');
      await w(1500);
      return { five, idle, set: await run(() => {}, 1500) };
    });
    console.log('帧/秒', JSON.stringify(m));
    ok('静止时不全速重画，看不见画面时不画', m.idle < 20 && m.set === 0);
  },
};
try {
  await GROUPS[group]();
} catch (e) {
  ok('走到底没有卡住', false, String(e).split('\n').slice(0, 6).join(' | '));
}
ok('没有脚本错误', !err.length, err.slice(0, 3));
console.log(group, bad ? `有 ${bad} 项不过` : '全过');
await b.close();
process.exitCode = bad ? 1 : 0;
