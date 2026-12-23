// 自助排查：先按现在的设置给答案，设置没问题再看核心的检查结果
import { edit, go, s } from './store';
import { play } from './sound';

export interface Answer { say: string; button: string; act: () => void; then?: string }
export const ASKS: { id: string; name: string; words: string; answer: () => Answer }[] = [
  { id: 'mute', name: '没声音', words: '为什么没声音 不响 听不到', answer: () =>
    !s.volume.master ? { say: '总音量被调到 0 了。', button: '调到 60%', act: () => edit(() => (s.volume.master = 0.6), '总音量调到 60% 了') }
    : !s.killSound.on ? { say: '「击杀音效」是关着的。', button: '打开它', act: () => edit(() => (s.killSound.on = true), '击杀音效打开了') }
    : !s.killSound.style && !Object.values(s.killSound.perWeapon).some(Boolean) ? { say: '「击杀音效」还没选用哪一套声音。', button: '去选一套', act: () => go('kill') }
    : { say: '软件里的声音设置都正常。先放一声，听听是不是从你戴的耳机里出来。', button: '放一声', act: () => play({ type: 'test' }), then: '听得到但游戏里没有：把 CS2 关掉重开一次。听不到：在 Windows 右下角的音量图标里，换成你的耳机。' } },
  { id: 'nofx', name: '没特效', words: '不显示 看不到 没效果 没图标', answer: () =>
    !s.effects.on && !s.killIcon.on ? { say: '「屏幕特效」和「击杀图标」都关着。', button: '都打开', act: () => edit(() => (s.effects.on = s.killIcon.on = true), '都打开了') }
    : { say: '设置都开着，多半是游戏的显示模式不对。在 CS2 的视频设置里，把显示模式改成「无边框窗口化」。', button: '在桌面上放一次', act: () => play({ type: 'screen', streak: 5, headshot: false }), then: '桌面上看得到：就是显示模式的事。看不到：更新一下显卡驱动。' } },
  { id: 'nocross', name: '准心不见了', words: '没准心 准星没了', answer: () =>
    !s.crosshair.on ? { say: '「准心」是关着的。', button: '打开它', act: () => edit(() => (s.crosshair.on = true), '准心打开了') }
    : { say: '准心开着。在 CS2 的视频设置里，把显示模式改成「无边框窗口化」就能看到。', button: '换个显眼的颜色', act: () => { edit(() => (s.crosshair.color = '#5dff8f'), '准心换成绿色了'); go('crosshair'); } } },
  { id: 'loud', name: '太吵了', words: '声音太大', answer: () => ({ say: `现在总音量是 ${Math.round(s.volume.master * 100)}%。`, button: '调小一半', act: () => edit(() => (s.volume.master = Math.round(s.volume.master * 50) / 100), '调小了一半') }) },
  { id: 'busy', name: '太花了', words: '太亮 晃眼 关特效', answer: () => ({ say: '把屏幕特效换成最轻的一套，击杀图标缩小。', button: '就这样', act: () => edit(() => { s.effects.preset = 'liteCompetitive'; s.effects.strength = 0.55; s.killIcon.look.scale = 0.65; }, '换成轻的了') }) },
  { id: 'lag', name: '游戏变卡', words: '掉帧 帧数 fps 卡顿', answer: () => ({ say: '屏幕特效最占性能，先关掉它看看。', button: '关掉屏幕特效', act: () => edit(() => (s.effects.on = false), '屏幕特效关掉了'), then: '还是卡：把「击杀图标」和「准心」也关掉试试，能分清是不是软件造成的。' }) },
];
