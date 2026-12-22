use super::*;

fn music(r: &mut Reader, m: &mut Music) {
    m.on = r.get("music_enabled", false);
    m.show_bar = r.get("music_show_player", true);
    m.volume = r.get("music_volume", 0.5);
    m.order = r.choice("music_play_mode", PlayOrder::Sequence, &[]);
    m.on_death = r.choice(
        "music_death_action",
        OnDeath::Play,
        &[("keep", "nothing"), ("none", "nothing")],
    );
    m.on_revive = r.choice("music_revive_action", OnRevive::Lower, &[]);
    m.revive_volume = r.bounded("music_revive_volume", 0., 1., 0.2);
    let custom = r.get("music_death_volume_custom", false);
    m.death_volume = custom.then_some(r.bounded("music_death_volume", 0., 1., 1.));
    m.fade = r.get("music_fade_enabled", true);
    m.fade_in_ms = r.seconds("music_fade_in_duration", 500);
    m.fade_out_ms = r.seconds("music_fade_out_duration", 300);
    m.current = r.opt("music_current_playlist", Some("默认"));
    if let Some(lists) = r.obj("music_playlists").as_object() {
        for (name, tracks) in lists {
            let Some(tracks) = tracks.as_array() else {
                r.bad("歌单");
                continue;
            };
            let mut songs = vec![];
            for t in tracks {
                let Some(path) = t
                    .as_str()
                    .or_else(|| t["path"].as_str())
                    .or_else(|| t["url"].as_str())
                    .filter(|s| !s.is_empty())
                else {
                    r.bad("歌曲地址");
                    continue;
                };
                let seconds = r.field(t, "duration", 0.0f64).round().max(0.) as u32;
                songs.push(Song {
                    title: r.field(t, "title", String::new()),
                    artist: r.field(t, "artist", String::new()),
                    path: path.into(),
                    seconds,
                });
            }
            m.playlists.push(Playlist {
                name: name.clone(),
                songs,
            });
        }
    } else {
        m.playlists.push(Playlist {
            name: "默认".into(),
            songs: vec![],
        });
    }
}
fn gain(r: &mut Reader, x: f32) -> f32 {
    if (1.0..=2.).contains(&x) && x > 1. {
        r.notes
            .push("开麦音板的音量超过了最大值，改成最大了".into());
        1.
    } else {
        x
    }
}
fn board(r: &mut Reader, b: &mut Soundboard) {
    b.on = r.get("voice_output_enabled", false);
    let volume = r.get("voice_output_volume", 1.);
    b.volume = gain(r, volume);
    b.mode = r.choice(
        "voice_output_mode",
        BoardMode::Replace,
        &[("覆盖", "replace"), ("混音", "mix"), ("自动", "auto")],
    );
    b.hear_self = r.get("voice_output_also_local", true);
    b.stop_key = r.opt("voice_output_stop_key", None);
    b.ptt = r.get("voice_output_ptt_enabled", true);
    b.ptt_key = r.text("voice_output_ptt_key", "v");
    b.ptt_release_ms = r.get("voice_output_ptt_delay", 500);
    b.microphone = r.opt("voice_output_microphone", None);
    if let Some(map) = r.obj("voice_output_slots").as_object() {
        let mut slots: Vec<_> = map.iter().collect();
        slots.sort_by_key(|(k, _)| k.parse::<usize>().unwrap_or(usize::MAX));
        for (_, v) in slots {
            let Some(path) = v["audio"].as_str().filter(|s| !s.is_empty()) else {
                r.bad("音板文件");
                continue;
            };
            let volume = r.field(v, "volume", 1.);
            b.slots.push(BoardSlot {
                name: r.field(v, "name", String::new()),
                key: r
                    .field::<Option<String>>(v, "key", None)
                    .unwrap_or_default(),
                path: path.into(),
                volume: gain(r, volume),
            });
        }
    }
    let f = &mut b.forward;
    f.on = r.get("sfx_forwarding_enabled", false);
    let o = r.obj("sfx_forwarding_options");
    f.kill_sound = r.field(o, "kill_sound", true);
    f.kill_voice = r.field(o, "kill_voice", true);
    f.switch_sound = r.field(o, "switch_weapon", false);
    f.reload_sound = r.field(o, "reload_sound", false);
    f.gun_sound = r.field(o, "gun_sound", false);
    f.death = r.field(o, "death_sound", false);
    let special = r.field(o, "special_sound", false);
    let round = r.field(o, "round_sound", false);
    // 不能把用户没有选中的声音转发给队友。
    f.cues = special && round;
    if special != round {
        r.notes.push(
            "「让队友听到」里的回合提示音先关了，因为旧版把它分成两个开关，你只开了一个".into(),
        );
    }
}
fn viewmodel(r: &mut Reader, v: &mut Viewmodel) {
    v.cycle_key = r.opt("viewmodel_cycle_key", Some("capslock"));
    v.auto = r.get("viewmodel_auto_switch_enabled", false);
    v.auto_key = r.opt("viewmodel_auto_switch_key", Some("v"));
    v.auto_every_ms = r.seconds("viewmodel_auto_switch_interval", 3000);
    let defaults = [
        (2., 2., -1., 68.),
        (-2., -2., -2., 54.),
        (1.5, 2., 2., 68.),
        (-2., -2., -2., 68.),
        (2., -2., 0., 54.),
    ];
    let presets = defaults
        .into_iter()
        .enumerate()
        .map(|(i, (x, y, z, fov))| ViewPreset {
            name: format!("预设{}", i + 1),
            key: Some(format!("f{}", i + 5)),
            fov,
            x,
            y,
            z,
        })
        .collect();
    v.presets = r.get("viewmodel_presets", presets);
    v.on = v.auto || !v.presets.is_empty();
}
pub(super) fn convert(r: &mut Reader, s: &mut Settings) {
    music(r, &mut s.music);
    board(r, &mut s.soundboard);
    viewmodel(r, &mut s.viewmodel);
    let u = &mut s.utility;
    u.on = r.get("utility_guide_enabled", false);
    u.key = r.text("utility_guide_hotkey", "=");
    u.trigger = r.choice(
        "utility_guide_mode",
        HoldOrToggle::Toggle,
        &[("长按", "hold"), ("切换", "toggle")],
    );
    u.opacity = r.get("utility_guide_opacity", 0.9);
    u.menu_opacity = r.get("utility_guide_menu_opacity", 0.8);
    u.scale = r.get("utility_guide_scale", 1.);
    u.x = r.get("utility_guide_position_x", 0.);
    u.y = r.get("utility_guide_position_y", 0.);
    u.show_ms = r.seconds("utility_guide_display_duration", 10000);
    u.sort = r.choice("utility_sort_mode", UtilitySort::Frequency, &[]);
    let a = &mut s.afterlife;
    a.on = r.get("fun_afterlife_enabled", false);
    a.modes = r.get("fun_afterlife_modes", a.modes.clone());
    a.platform = r.text("fun_afterlife_platform", "douyin");
    a.url = r.opt("fun_afterlife_url", None);
    a.mobile = r.get("fun_afterlife_mobile_ua", true);
    a.side = r.choice("fun_afterlife_side", Side::Right, &[]);
    a.height = r.get("fun_afterlife_height_ratio", 0.82);
    a.delay_ms = r.get("fun_afterlife_delay_ms", 800);
    a.max_per_match = r.get("fun_afterlife_max_per_match", 0);
    a.max_stay_ms = r.seconds("fun_afterlife_max_stay_sec", 180000);
    a.browser = r.opt("fun_afterlife_browser_path", None);
}
