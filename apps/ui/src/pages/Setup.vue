<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import type { SetTab } from '../catalog';
import { call, choose, chooseSave, openUrl } from '../core';
import type { UpdateAct } from '../gen/UpdateAct';
import { DEFAULTS } from '../defaults';
import type { Diagnosis } from '../gen/Diagnosis';
import type { LogLine } from '../gen/LogLine';
import type { Settings } from '../gen/Settings';
import type { Snapshot } from '../gen/Snapshot';
import { keyUses } from '../keys';
import { play } from '../sound';
import { edit, flush, go, s, status, toast, ui } from '../store';
import KeyPick from '../parts/KeyPick.vue';
import More from '../parts/More.vue';
import { box } from '../take';
import Row from '../parts/Row.vue';
import Seg from '../parts/Seg.vue';
import Slide from '../parts/Slide.vue';
import StyleMenu from '../parts/StyleMenu.vue';
import Sw from '../parts/Sw.vue';
import { real } from '../stage';
const up = computed(() => ui.update);
const update = (act: UpdateAct) => call({ cmd: 'update', act }).catch(e => toast(typeof e === 'string' ? e : '没成功，再试一次'));
// 自己点的才说「已经是最新」，后台查的不出声
let asked = false;
const look = () => { asked = true; void update('check'); };
watch(() => up.value?.step.type, t => { if (asked && t !== 'checking') { asked = false; if (t === 'idle' && !up.value?.must) toast('已经是最新的了'); } });
const TABS: [SetTab, string][] = [['general', '常规'], ['keys', '快捷键'], ['backup', '备份和恢复'], ['check', '检查问题']];
const snaps = ref<Snapshot[]>([]), name = ref(''), sure = ref(''), logs = ref<LogLine[]>([]);
const uses = computed(() => keyUses());
const load = async () => { snaps.value = await call<Snapshot[]>({ cmd: 'snapshots' }).catch(() => []); };
const loadLogs = async () => { logs.value = await call<LogLine[]>({ cmd: 'recent' }).catch(() => []); };
onMounted(() => { void load(); void loadLogs(); });
watch(() => box.kits, load);
watch(() => ui.setTab, t => { sure.value = ''; if (t === 'backup') void load(); if (t === 'check') void loadLogs(); });
const when = (n: number) => new Date(n * 1000).toLocaleString('zh-CN', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' });
const clock = (n: number) => new Date(n).toLocaleTimeString('zh-CN', { hour12: false });
const bad = (e: unknown, say: string) => toast(typeof e === 'string' ? e : say);
async function save() { await flush(); try { await call({ cmd: 'takeSnapshot', name: name.value.trim() || '我的方案' }); name.value = ''; await load(); toast('存好了'); } catch (e) { bad(e, '没存成，看看硬盘是不是满了'); } }
const menu = ref(''), naming = ref('');
const openMenu = (x: Snapshot) => { menu.value = menu.value === x.id ? '' : x.id; naming.value = x.name; sure.value = ''; };
async function rename(x: Snapshot) { const to = naming.value.trim(); if (to && to !== x.name) try { await call({ cmd: 'renameSnapshot', id: x.id, name: to }); await load(); toast(`改名叫「${to}」了`); } catch (e) { bad(e, '没改成'); } menu.value = ''; }
async function over(x: Snapshot) { await flush(); try { await call({ cmd: 'updateSnapshot', id: x.id }); await load(); toast(`「${x.name}」更新成现在的设置了。原来那份也留着`); } catch (e) { bad(e, '没存成'); } menu.value = ''; }
const LINKS: [string, string, string][] = [['site', '官网', '下载、看教程'], ['community', '素材社区', '别人做好的声音、图标，下载了拖进来就能用'], ['video', 'B 站', '看作者发的教程和新功能'], ['source', '开源代码', '看看软件是怎么做的'], ['rescue', '疑难解决包', '软件打不开、装不上时，用它自动找原因']];
const links = computed(() => LINKS.filter(([k]) => ui.links[k]));
const qq = async () => { await navigator.clipboard.writeText(ui.links.qq).then(() => toast('群号复制好了，去 QQ 里搜'), () => toast('没复制成，再点一次')); };
async function back(x: Snapshot) { await flush(); try { await call({ cmd: 'restoreSnapshot', id: x.id }); toast(`换成「${x.name}」了。原来的也存了一份`); await load(); } catch (e) { toast(typeof e === 'string' ? e : '这一份打不开了'); } }
async function give(x: Snapshot) { const path = await chooseSave(`${x.name}.fanpai`); if (path) try { await call({ cmd: 'exportKit', id: x.id, path }); toast('存成文件了，发给朋友，拖进软件就能用'); } catch (e) { toast(typeof e === 'string' ? e : '没存成'); } }
async function get() { const [path] = await choose(); if (path) try { const k = await call<Snapshot>({ cmd: 'importKit', path }); await load(); toast(`收到「${k.name}」，点「换成这份」就能用`); } catch (e) { toast(typeof e === 'string' ? e : '这个文件不是方案'); } }
async function drop(x: Snapshot) { if (sure.value !== x.id) { sure.value = x.id; return; } await call({ cmd: 'deleteSnapshot', id: x.id }).catch(() => {}); sure.value = ''; await load(); }
async function factory() { await flush(); try { await call({ cmd: 'takeSnapshot', name: '恢复默认之前' }); } catch (e) { return toast(typeof e === 'string' ? e : '没存下现在的样子，先不恢复'); } wipe(); await load(); }
const wipe = () => edit(() => { const d: Settings = structuredClone(DEFAULTS); const keep = { gameDir: s.general.gameDir, steamId: s.general.steamId, gsiPort: s.general.gsiPort, onboarded: true }; const all = d as unknown as Record<string, unknown>; delete all.hudRule; for (const k in all) (s as unknown as Record<string, unknown>)[k] = all[k]; Object.assign(s.general, keep); }, '全部恢复成刚装好的样子');
async function copy() {
  const d = await call<Diagnosis>({ cmd: 'diagnose' }).catch(() => null);
  await loadLogs();
  const lines = [`${ui.name} ${ui.version}`, ...(d?.checks.filter(c => c.id !== 'game_dir').map(c => `${c.ok ? '正常' : '有问题'}  ${c.now}`) ?? ['没查出结果']), '', ...logs.value.slice(0, 40).map(l => `${clock(l.at)}  ${l.what}  ${l.result}`)];
  await navigator.clipboard.writeText(lines.join('\n')).then(() => toast('复制好了，直接粘贴给帮你的人。里面没有账号和文件位置'), () => toast('没复制成，再点一次'));
}
async function dir() { const [d] = await choose(true); if (d) { s.general.gameDir = d; await flush(); } }
async function repair() { try { await call({ cmd: 'repairGame' }); toast('重新装好了。CS2 开着的话，关掉重开一次'); } catch (e) { toast(typeof e === 'string' ? e : '没装成，先把 CS2 关掉再试'); } }
const MAPS = [['de_mirage', 'Mirage'], ['de_dust2', 'Dust II'], ['de_inferno', 'Inferno'], ['de_nuke', 'Nuke'], ['de_ancient', 'Ancient'], ['de_anubis', 'Anubis'], ['de_overpass', 'Overpass'], ['de_train', 'Train'], ['de_vertigo', 'Vertigo']];
const maps = computed(() => [...MAPS, ...Object.keys(s.mapKits.maps).filter(m => !MAPS.some(x => x[0] === m)).map(m => [m, m])]);
const other = ref('');
function addMap() { const m = other.value.trim().toLowerCase(); if (maps.value.some(x => x[0] === m)) { other.value = ''; toast('这张地图上面已经有了'); } else if (/^\w+$/.test(m) && mine.value.length) { setMap(m, mine.value[0].id); other.value = ''; } else toast('地图名是英文的，比如 de_cache，在控制台里能看到'); }
const mine = computed(() => snaps.value.filter(x => !x.auto));
const setMap = (m: string, id: string) => { if (id) s.mapKits.maps[m] = id; else delete s.mapKits.maps[m]; };
</script>
<template>
  <div class="wrap narrow">
    <div class="hd"><h1>设置</h1><p>软件本身的选项，和游戏里的效果无关</p></div>
    <div class="tabs" role="tablist"><button v-for="[k, n] in TABS" :key="k" role="tab" :aria-selected="ui.setTab === k" @click="ui.setTab = k">{{ n }}</button></div>
    <section v-if="ui.setTab === 'general' && (up?.version || up?.must)" class="pane">
      <h2>{{ up.version ? `新版 ${up.version}` : '这一版不能再用了' }}</h2><p v-if="up.must">现在这一版不再支持，更新以后才能保证正常。</p>
      <ul v-if="up.notes.length" class="notes"><li v-for="n in up.notes" :key="n">{{ n }}</li></ul>
      <p v-if="up.step.type === 'failed'" class="no" role="alert">{{ up.step.why }}</p>
      <div class="bar"><template v-if="up.step.type === 'got'"><button class="btn go" @click="update('install')">安装</button><small>软件会先关掉，装好再打开。设置都还在</small></template><template v-else-if="up.step.type === 'getting'"><progress :value="up.step.percent" max="100" aria-label="下载进度"></progress><b>{{ up.step.percent }}%</b></template><button v-else-if="up.canGet" class="btn go" @click="update('get')">下载新版</button><button v-else-if="up.page" class="btn go" @click="openUrl(up.page)">去网页下载</button></div>
    </section>
    <section v-if="ui.setTab === 'general'" class="pane list">
      <Row name="重新走一遍新手引导" say="三步，一分钟"><button class="btn" @click="ui.step = 1; go('guide')">开始</button></Row>
      <Row name="CS2 位置" :say="status.gameDir ?? '没找到，点右边自己选'"><button class="btn" @click="dir">更换</button></Row>
      <Row name="文字大小"><Seg v-model="s.general.bigText" label="文字大小" :options="[[false, '标准'], [true, '大一点']]" /></Row>
      <Row name="开机启动"><Sw v-model="s.general.autostart" label="开机启动" /></Row>
      <Row name="关掉窗口后继续工作" say="窗口完全退出，声音和特效照常有"><Sw v-model="s.general.keepRunning" label="关掉窗口后继续工作" /></Row>
      <Row name="看别人打的时候不出声" say="阵亡后看队友、看比赛都算，击杀画面也不放"><Sw v-model="s.general.muteSpectating" label="看别人打的时候不出声" /></Row>
      <Row name="游戏里的小提示" say="切换功能时，在角落说一声"><Sw v-model="s.general.osd" label="游戏里的小提示" /></Row>
      <Row v-if="s.general.osd" name="小提示放哪"><select v-model="s.general.osdCorner" aria-label="小提示放哪"><option value="bottomRight">右下角</option><option value="bottomLeft">左下角</option><option value="topRight">右上角</option><option value="topLeft">左上角</option></select><button class="btn" @click="real({ type: 'hint' })">看一下</button></Row>
      <Row name="这个窗口少一点动画" say="电脑卡的时候打开，不影响游戏里的效果"><Sw v-model="s.general.calmUi" label="这个窗口少一点动画" /></Row>
      <Row name="不同素材调到差不多响"><Sw v-model="s.volume.normalize" label="不同素材调到差不多响" /></Row>
      <Row name="版本" :say="up?.step.type === 'failed' && !up.version ? up.step.why : ''"><small>{{ ui.version }}</small><button v-if="up" class="btn" :disabled="up.step.type === 'checking' || up.step.type === 'getting'" @click="look">{{ up.step.type === 'checking' ? '正在看…' : '看看有没有新版' }}</button></Row>
    </section>
    <section v-if="ui.setTab === 'general' && (links.length || ui.links.qq)" class="pane list"><h2>找素材、问问题</h2><Row v-for="[k, n, t] in links" :key="k" :name="n" :say="t"><button class="btn" @click="openUrl(ui.links[k])">打开</button></Row><Row v-if="ui.links.qq" name="QQ 群" :say="ui.links.qq"><button class="btn" @click="qq">复制群号</button></Row></section>
    <section v-if="ui.setTab === 'keys'" class="pane list"><Row v-for="u in uses" :key="u.name" :name="u.name" :say="u.on ? '' : '这个功能现在关着'"><KeyPick :model-value="u.get()" :label="u.name" clear @update:model-value="u.set($event)" /></Row></section>
    <template v-else-if="ui.setTab === 'backup'">
      <section class="pane"><h2>存一份现在的设置</h2><form class="bar" @submit.prevent="save"><input v-model="name" class="txt wide" type="text" maxlength="24" placeholder="起个名字，比如「上分用」" aria-label="给这一份起个名字" /><button class="btn go">存下来</button><button type="button" class="btn" @click="get">打开朋友给的方案</button></form></section>
      <section class="pane list"><Row v-for="x in snaps" :key="x.id" :name="x.name" :say="when(x.at) + (x.auto ? '，自动存的' : '')"><button class="btn" @click="back(x)">换成这份</button><button v-if="!x.auto" class="btn" @click="give(x)">发给朋友</button><StyleMenu v-model="naming" :open="menu === x.id" :name="x.name" :sure="sure === x.id" @toggle="openMenu(x)" @rename="rename(x)" @remove="drop(x)"><button v-if="!x.auto" type="button" class="btn" @click="over(x)">用现在的设置盖掉</button></StyleMenu></Row><p v-if="!snaps.length" class="note">还没有存过。每次大改之前，软件也会自动存一份。</p></section>
      <section class="pane list"><Row name="按地图自动换" say="进到哪张图，就换成你给它选的那份"><Sw v-model="s.mapKits.on" label="按地图自动换" /></Row><template v-if="s.mapKits.on"><p v-if="!mine.length" class="note">先在上面存几份，才能给地图选。</p><template v-else><Row v-for="[m, n] in maps" :key="m" :name="n"><select :value="s.mapKits.maps[m] ?? ''" :aria-label="`${n} 用哪一份`" @change="setMap(m, ($event.target as HTMLSelectElement).value)"><option value="">不换</option><option v-for="x in mine" :key="x.id" :value="x.id">{{ x.name }}</option></select></Row><form class="row" @submit.prevent="addMap"><span>别的地图</span><input v-model="other" class="txt" type="text" maxlength="40" placeholder="de_cache" aria-label="别的地图的名字" /><button class="btn" :disabled="!other.trim()">加上</button></form></template></template></section>
      <section class="pane list"><Row name="全部恢复成刚装好的样子" say="现在的样子会先存一份，后悔了能换回来"><button class="btn" @click="factory">恢复默认</button></Row></section>
    </template>
    <template v-else-if="ui.setTab === 'check'">
      <section class="pane list">
        <Row name="没声音、没特效？" say="说一下哪里不对，软件帮你找原因"><button class="btn go" @click="ui.help = ''">帮我查</button></Row>
        <Row name="游戏数据" :say="status.game?.connected ? '软件正在收到 CS2 的消息' : '打开 CS2 进一局就会有'"><small>{{ status.game?.connected ? '正常' : '还没收到' }}</small></Row>
        <Row name="游戏里的文件" :say="status.gameNeedsRestart ? 'CS2 要关掉重开一次才生效' : ''"><small>{{ status.gameFilesOk ? '装好了' : '有问题' }}</small><button class="btn" @click="repair">重新装</button></Row>
        <Row name="声音从哪里出" :say="status.outputDevice ?? '没有找到耳机或音箱'"><button class="btn" @click="play({ type: 'test' })">放测试音</button></Row>
      </section>
      <section class="pane list"><div class="bar sp"><h2>最近发生的事</h2><button class="btn" @click="loadLogs">刷新</button></div><Row v-for="(l, i) in logs" :key="i" :name="l.what" :say="l.result"><small :class="{ no: !l.played }">{{ clock(l.at) }}</small></Row><p v-if="!logs.length" class="note">进游戏杀几个人，这里会写明每一次放了什么、没放是为什么。</p></section>
      <section class="pane"><More name="高级"><Row name="把检查结果复制给别人" say="让人帮你看问题时用"><button class="btn" @click="copy">复制</button></Row><Row name="日志文件夹"><button class="btn" @click="call({ cmd: 'openFolder', what: 'logs' }).catch(() => {})">打开</button></Row><Slide v-model="s.general.gsiPort" name="接收端口" :min="1024" :max="65535" /><Row name="记详细日志" say="让人帮你查问题时才需要打开"><Sw v-model="s.general.debugLog" label="记详细日志" /></Row></More></section>
    </template>
  </div>
</template>
