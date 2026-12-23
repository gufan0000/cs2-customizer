// 功能目录：名字、说明、去处、用户会怎么搜。界面上出现的功能名都从这里取，一个功能只有一个名字。
import type { Settings } from './gen/Settings';

export type PageId = 'home' | 'lib' | 'set' | 'guide' | FnId;
export type FnId = 'kill' | 'voice' | 'gun' | 'swap' | 'cues' | 'effects' | 'icon' | 'crosshair' | 'flash' | 'hud' | 'magnifier' | 'view' | 'utility' | 'music' | 'board' | 'afterlife';

export interface Fn {
  name: string;
  say: string;
  /** 用户会搜的说法 */
  words: string;
  /** 开关在设置里的位置。切枪和换弹是两个设置、一个开关 */
  on: (s: Settings) => { on: boolean }[];
}
export const FN: Record<FnId, Fn> = {
  kill: { name: '击杀音效', say: '杀人时放一声，连杀越多越响亮', words: '杀人声音 音效 连杀 击杀声', on: s => [s.killSound] },
  voice: { name: '击杀语音', say: '杀人时有人喊「双杀」「三杀」', words: '喊话 报数 doublekill 语音播报', on: s => [s.killVoice] },
  gun: { name: '换掉枪声', say: '开枪时放你选的枪声，压低游戏原声', words: '枪声 开枪 开火 枪声替换', on: s => [s.gunSound] },
  swap: { name: '切枪换弹声', say: '切枪和换弹时放一声', words: '换子弹 切刀 拔枪', on: s => [s.switchSound, s.reloadSound] },
  cues: { name: '死亡回合提示', say: '被杀、回合输赢、下包、残血时提醒你', words: '被杀 死亡音效 C4 下包 MVP 残血 投掷物 回合音效', on: s => [s.cues] },
  effects: { name: '屏幕特效', say: '杀人时屏幕边缘炸开火花、闪电', words: '特效 边缘 火花 闪电 炫酷', on: s => [s.effects] },
  icon: { name: '击杀图标', say: '杀人时屏幕中间弹出图标', words: '图标 徽章 CF图标 大小 位置', on: s => [s.killIcon] },
  crosshair: { name: '准心', say: '在屏幕中间画一个你自己的准心', words: '准星 十字 颜色 准心颜色 分享码 快速回正', on: s => [s.crosshair] },
  flash: { name: '闪光弹变色', say: '被闪白时换成你选的颜色，不再刺眼', words: '闪光弹 白屏 刺眼 被闪', on: s => [s.flash] },
  hud: { name: '血量变色', say: '血量和子弹数的颜色，跟着残血、击杀变', words: 'HUD 血条 子弹 残血', on: s => [s.hud] },
  magnifier: { name: '右键放大', say: '没镜子的枪，按右键也能放大', words: '放大镜 倍镜 开镜 zoom', on: s => [s.magnifier] },
  view: { name: '持枪位置', say: '枪在画面里靠左靠右，按键切换', words: '视角 viewmodel 手臂 左手', on: s => [s.viewmodel] },
  utility: { name: '道具瞄点', say: '看图学丢烟、丢火', words: '投掷物 烟雾弹 教学', on: s => [s.utility] },
  music: { name: '阵亡后放歌', say: '死了自动放歌，复活自动停', words: '音乐 歌单 放歌', on: s => [s.music] },
  board: { name: '按键放声音', say: '按一个键，让队友听到你放的声音', words: '音板 变声 队友 麦克风 语音 开麦', on: s => [s.soundboard] },
  afterlife: { name: '阵亡后刷视频', say: '死了自动打开短视频，复活自动收起', words: '抖音 短视频 B站', on: s => [s.afterlife] },
};
export const DIR: [string, FnId[]][] = [
  ['声音', ['kill', 'voice', 'gun', 'swap', 'cues']],
  ['画面', ['effects', 'icon', 'crosshair', 'flash', 'hud', 'magnifier', 'view', 'utility']],
  ['音乐和其他', ['music', 'board', 'afterlife']],
];
export const groupOf = (id: PageId) => DIR.find(([, l]) => l.includes(id as FnId))?.[0] ?? '设置';
/** 这几页看得到背后的画面 */
export const STAGE: PageId[] = ['home', 'guide', 'effects', 'icon', 'crosshair', 'flash', 'hud', 'magnifier'];

export type SetTab = 'general' | 'keys' | 'backup' | 'check';
/** 不是独立功能、但用户会搜的东西 */
export const MORE: { name: string; say: string; go: PageId; tab?: SetTab; words: string }[] = [
  { name: '总音量', say: '所有声音一起调大调小', go: 'kill', words: '声音太大 太小 调音量' },
  { name: '快捷键', say: '看有哪些按键、改按键', go: 'set', tab: 'keys', words: '热键 按键 冲突' },
  { name: '备份和恢复', say: '改乱了，回到以前的样子', go: 'set', tab: 'backup', words: '还原 重置 撤销 方案 分享 快照' },
  { name: '文字大小', say: '界面上的字调大一点', go: 'set', tab: 'general', words: '字太小 看不清 字体' },
  { name: '导入素材', say: '装别人做的声音包、图标包', go: 'lib', words: '压缩包 zip 素材 下载' },
  { name: '自己做一套声音', say: '用自己的音频拼一套，装好就用上', go: 'lib', words: '自定义 自制 合成 录音 mp3 自己的声音 DIY' },
  { name: '自己做击杀图标', say: '一格一格换图片、动图、短视频', go: 'icon', words: '自定义 自制 视频 gif 图集 抠图 绿幕 DIY 编辑' },
  { name: '导出素材', say: '把一套素材存成压缩包发给别人', go: 'lib', words: '分享 打包 备份素材' },
  { name: '换 CS2 位置', say: '软件找错了游戏文件夹时用', go: 'set', tab: 'general', words: '路径 目录 安装位置' },
  { name: '死斗怎么算连杀', say: '按回合算，还是按这条命算', go: 'kill', words: '死斗模式 官匹 竞技 连杀' },
  { name: '看队友时静音', say: '看别人打的时候不出声', go: 'set', tab: 'general', words: '观战 静音' },
  { name: '官网、社区、QQ 群', say: '找素材、问问题', go: 'set', tab: 'general', words: '客服 联系 作者 交流群 加群 网站 教程 B站 bilibili 反馈' },
  { name: '开机启动', say: '开电脑就自动打开', go: 'set', tab: 'general', words: '自启' },
];

export interface GunDef { id: string; name: string }
const g = (s: string): GunDef[] => s.split(',').map(x => { const [id, name] = x.split(':'); return { id, name }; });
/** 和 crates/model/src/weapon.rs 对应 */
export const GUNS: [string, GunDef[]][] = [
  ['手枪', g('glock:Glock-18,usp:USP-S,hkp2000:P2000,p250:P250,fiveseven:FN57,cz75a:CZ75,elite:双持贝瑞塔,deagle:沙漠之鹰,revolver:R8,tec9:Tec-9,taser:宙斯')],
  ['冲锋枪', g('mac10:MAC-10,mp9:MP9,mp7:MP7,ump45:UMP-45,p90:P90,bizon:PP-野牛,mp5sd:MP5-SD')],
  ['步枪', g('ak47:AK-47,m4a1:M4A4,m4a1_silencer:M4A1-S,famas:法玛斯,galilar:加利尔,aug:AUG,sg556:SG 553')],
  ['狙击枪', g('awp:AWP,ssg08:SSG 08,scar20:SCAR-20,g3sg1:G3SG1')],
  ['重武器', g('nova:新星,xm1014:XM1014,mag7:MAG-7,sawedoff:截短霰弹枪,m249:M249,negev:内格夫')],
  ['近战投掷', g('knife:匕首,hegrenade:手雷,molotov:燃烧瓶,incgrenade:燃烧弹')],
];
/** 只有切到手上的声音用得着，不进击杀那边的表 */
export const THROWN = g('flashbang:闪光弹,smokegrenade:烟雾弹,decoy:诱饵弹');
export const gunName = (id: string) => [...GUNS.flatMap(([, l]) => l), ...THROWN].find(x => x.id === id)?.name ?? id;
export const SHOUT = ['', '一杀', '双杀', '三杀', '四杀', '五杀'];
/** 游戏自带的 11 种 HUD 颜色 */
export const HUD_COLORS: [string, string][] = [['默认', '#4a90d9'], ['白', '#ffffff'], ['浅蓝', '#7ec8e3'], ['深蓝', '#2e5090'], ['紫', '#9b59b6'], ['红', '#e74c3c'], ['橙', '#e67e22'], ['黄', '#f1c40f'], ['绿', '#2ecc71'], ['青', '#1abc9c'], ['粉', '#e91e8f']];
