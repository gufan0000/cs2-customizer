use crate::normalize;
use model::{proto::LegacyReport, settings::*, weapon::WEAPONS};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::BTreeSet;
mod audio;
mod hud;
mod kits;
mod media;
mod visual;
pub use kits::import_kits;

// 只有读取过的顶层键才计入迁移，额外字段自动进入留底清单。
struct Reader<'a> {
    raw: &'a Value,
    used: BTreeSet<String>,
    notes: Vec<String>,
}
impl<'a> Reader<'a> {
    fn value(&mut self, k: &str) -> &'a Value {
        if let Some(v) = self.raw.get(k) {
            self.used.insert(k.into());
            v
        } else {
            &Value::Null
        }
    }
    fn bad(&mut self, name: &str) {
        self.notes
            .push(format!("{name} 无效，已用默认值"));
    }
    fn get<T: DeserializeOwned>(&mut self, k: &str, d: T) -> T {
        let v = self.value(k);
        if self.raw.get(k).is_none() {
            return d;
        }
        self.parse(v, k, d)
    }
    fn parse<T: DeserializeOwned>(&mut self, v: &Value, k: &str, d: T) -> T {
        T::deserialize(v).unwrap_or_else(|_| {
            self.bad(k);
            d
        })
    }
    fn field<T: DeserializeOwned>(&mut self, v: &Value, k: &str, d: T) -> T {
        if let Some(x) = v.get(k) {
            self.parse(x, k, d)
        } else {
            d
        }
    }
    fn obj(&mut self, k: &str) -> &'a Value {
        let v = self.value(k);
        if self.raw.get(k).is_some() && !v.is_object() {
            self.bad(k);
            return &Value::Null;
        }
        v
    }
    fn text(&mut self, k: &str, d: &str) -> String {
        self.get(k, d.to_owned())
    }
    fn opt(&mut self, k: &str, d: Option<&str>) -> Option<String> {
        self.get(k, d.map(String::from))
            .filter(|s| !s.trim().is_empty())
    }
    fn choice<T: DeserializeOwned>(&mut self, k: &str, d: T, aliases: &[(&str, &str)]) -> T {
        if self.raw.get(k).is_none() {
            return d;
        }
        let value = self.text(k, "");
        let text = value.trim();
        let text = aliases
            .iter()
            .find(|(a, _)| *a == text)
            .map_or(text, |(_, b)| *b);
        let mut camel = String::new();
        let mut upper = false;
        for c in text.chars() {
            if c == '_' {
                upper = true;
            } else if upper {
                camel.push(c.to_ascii_uppercase());
                upper = false;
            } else {
                camel.push(c);
            }
        }
        self.parse(&Value::String(camel), k, d)
    }
    fn seconds(&mut self, k: &str, d: u32) -> u32 {
        let n = self.get(k, d as f64 / 1000.) * 1000.;
        if (0.0..=u32::MAX as f64).contains(&n) {
            n.round() as u32
        } else {
            self.bad(k);
            d
        }
    }
    fn bounded(&mut self, k: &str, lo: f32, hi: f32, d: f32) -> f32 {
        let v = self.get(k, d);
        if (lo..=hi).contains(&v) {
            v
        } else {
            self.bad(k);
            d
        }
    }
}

fn upgrade(v: &mut Value, notes: &mut Vec<String>) {
    let version = v.get("config_schema_version").map_or(0, |x| {
        x.as_u64().unwrap_or_else(|| {
            notes.push("旧设置里没写版本，按最早的版本读的".into());
            0
        })
    });
    if version < 2 && v["music_enabled"] == true && v["music_game_link_enabled"] == false {
        v["music_enabled"] = json!(false);
    }
    if version < 3 {
        v["nav_frequent_enabled"] = json!(false);
        v["config_schema_version"] = json!(3);
    }
}

const SKIP: &[&str] = &[
    "config_schema_version",
    "music_game_link_enabled",
    "nav_frequent_enabled",
    "seeded_config_repaired_qa001",
    "announcement_only_on_update",
    "usage_report_enabled",
    "usage_install_id",
    "usage_last_sent_ts",
    "crash_report_prompt",
    "crash_report_last_ts",
    "window_geometry",
    "window_width",
    "window_height",
    "use_saved_size",
    "compact_mode",
    "theme_mode",
    "ui_theme",
    "ui_expert_mode",
    "kill_icon_base_height",
    "kill_icon_recent_styles",
    "kill_icon_fps_1",
    "kill_icon_fps_2",
    "kill_icon_fps_3",
    "kill_icon_fps_4",
    "kill_icon_fps_5",
    "flash_current_image_index",
    "flash_current_audio_index",
    "crosshair_renderer",
    "hud_rules_version",
    "hud_keymap_enabled",
    "hud_color_mode",
    "music_bar_expanded",
    "music_current_index",
    "music_current_position",
    "music_is_playing",
    "music_default_song_added",
    "audio_policy_profile",
    "audio_event_timeline_enabled",
];

pub fn import_legacy(raw: &Value) -> (Settings, LegacyReport) {
    let mut report = LegacyReport::default();
    let Some(input) = raw.as_object() else {
        report.notes.push("旧设置文件坏了，只能从头设置".into());
        return (Settings::default(), report);
    };
    let mut data = raw.clone();
    upgrade(&mut data, &mut report.notes);
    let mut r = Reader {
        raw: &data,
        used: BTreeSet::new(),
        notes: vec![],
    };
    let mut s = Settings::default();
    let g = &mut s.general;
    g.game_dir = r.opt("csgo_dir", None);
    g.steam_id = r.opt("player_steamid", None);
    g.gsi_port = r.get("gsi_port", 3000);
    g.mode = r.choice(
        "mode",
        GameMode::Match,
        &[
            ("1. 官匹竞技", "match"),
            ("2. aim rush", "match"),
            ("3. 死斗模式", "deathmatch"),
        ],
    );
    g.mute_spectating = r.get("spectator_mode_mute", true);
    g.osd = r.get("osd_enabled", true);
    g.osd_corner = r.choice("osd_corner", Corner::BottomRight, &[]);
    g.big_text = r.bounded("ui_font_scale", 0.5, 3., 1.) > 1.;
    // 搬家后要让用户看到「都搬过来了」那一页，那一页还负责把游戏里的文件放好
    r.value("onboarding_completed");
    g.onboarded = false;
    g.debug_log = r.get("debug_file_log", false) | r.get("debug_mode", false);
    g.keep_running = match r.text("close_action", "ask").as_str() {
        "exit" => false,
        "tray" | "ask" => true,
        _ => {
            r.bad("关闭方式");
            true
        }
    };
    // 内容由 import_kits 存成方案
    r.value("map_preset_rules");
    s.map_kits.on = r.get("map_preset_enabled", false);
    audio::convert(&mut r, &mut s);
    visual::convert(&mut r, &mut s);
    hud::convert(&mut r, &mut s.hud);
    media::convert(&mut r, &mut s);
    for key in input.keys() {
        if SKIP.contains(&key.as_str()) {
            continue;
        }
        if r.used.contains(key) {
            report.settings += 1;
        } else {
            report.kept.push(key.clone());
        }
    }
    // 带程序内部名字的不给用户看，只说有几项
    let (odd, plain): (Vec<_>, Vec<_>) = r
        .notes
        .into_iter()
        .partition(|n| n.starts_with(|c: char| c.is_ascii()));
    report.notes.extend(plain);
    if !odd.is_empty() {
        report
            .notes
            .push(format!("有 {} 项旧设置的值不对，换成了默认的", odd.len()));
    }
    report.notes.extend(normalize(&mut s));
    (s, report)
}
