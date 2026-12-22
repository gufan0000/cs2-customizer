import raw from './gen/defaults.json';
import type { HudRule } from './gen/HudRule';
import type { Settings } from './gen/Settings';
/** 刚装好时的样子，由 crates/model 生成 */
export const DEFAULTS = { ...raw.settings, hudRule: raw.hudRule } as unknown as Settings & { hudRule: HudRule };
