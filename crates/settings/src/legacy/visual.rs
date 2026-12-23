use super::audio::style;
use super::*;
use crate::normalize::color;
use serde::Deserialize;

fn effects(r: &mut Reader, e: &mut Effects) {
    e.on = r.get("screen_effects_enabled", false) & r.get("screen_edge_flash_enabled", true);
    e.play = r.choice("screen_effects_play_mode", EffectPlay::Streak, &[]);
    let i = r.bounded("screen_edge_flash_intensity", 0.05, 1., 0.35);
    let t = r.bounded("screen_edge_flash_thickness", 2., 80., 12.);
    let d = r.bounded("screen_edge_flash_duration_ms", 80., 2500., 260.);
    e.headshot_boost = r.bounded("screen_edge_flash_headshot_boost", 1., 3., 1.25);
    use EffectPreset::*;
    let score = i * 0.55
        + t / 80. * 0.2
        + (d / 420.).min(1.) * 0.15
        + ((e.headshot_boost - 1.) / 1.2).min(1.) * 0.1;
    e.preset = if r.raw.get("screen_effects_preset").is_some() {
        r.choice("screen_effects_preset", ImpactSparks, &[])
    } else if score <= 0.30 {
        LiteCompetitive
    } else if score >= 0.58 {
        FrenzyKill
    } else {
        ImpactSparks
    };
    // 老滑块只参与无预设时的推断。真正画出来的宽度和时长由预设决定。
    e.strength = 1.;
    (e.width, e.duration_ms) = match e.preset {
        LiteCompetitive => (0.080, 300),
        ImpactSparks => (0.106, 420),
        FrenzyKill => (0.128, 540),
        BlueStorm => (0.120, 590),
        NeonPulse => (0.118, 640),
        ToxicSurge => (0.116, 610),
        AmberOverdrive => (0.136, 690),
        FrostShock => (0.124, 670),
    };
}

fn icon(r: &mut Reader, i: &mut KillIcon) {
    i.on = r.get("kill_icon_enabled", false);
    i.style = r.opt("kill_icon_style", Some("默认"));
    i.fade = r.get("kill_icon_fade_enabled", true);
    i.headshot = r.get("kill_icon_headshot_enabled", true);
    i.hidden = r.get("kill_icon_hidden_styles", vec![]);
    let width = r.bounded("kill_icon_base_width", 1., 4096., 350.) / 350.;
    let scale = r.bounded("kill_icon_scale", 0.1, 4., 1.);
    let x = r.get("kill_icon_offset_x", 0.);
    let y = r.get("kill_icon_offset_y", 0.);
    let opacity = r.get("kill_icon_opacity", 1.);
    let make = |x, y: f32, scale: f32| IconLook {
        x,
        y: y + 320.,
        scale: scale * width,
        opacity,
        fps: None,
    };
    i.look = make(x, y, scale);
    if let Some(layouts) = r.obj("kill_icon_style_layouts").as_object() {
        for (name, v) in layouts {
            if !v.is_object() {
                r.bad("图标布局");
                continue;
            }
            let k = r.field(v, "scale", scale);
            let k = if (0.1..=4.).contains(&k) {
                k
            } else {
                r.bad("图标大小");
                scale
            };
            i.per_style.insert(
                name.clone(),
                make(r.field(v, "x", x), r.field(v, "y", y), k),
            );
        }
    }
}

fn rgb(r: &mut Reader, k: &str, flash: bool) -> String {
    let d = if flash { "white" } else { "green" };
    let v = r.text(k, d).trim().to_ascii_lowercase();
    match v.as_str() {
        "red" => "#ff0000",
        "green" => "#00ff00",
        "blue" => "#0000ff",
        "yellow" => "#ffff00",
        "cyan" => "#00ffff",
        "white" => "#ffffff",
        "black" if flash => "#000000",
        "magenta" if flash => "#ff00ff",
        "orange" if flash => "#ffa500",
        x if color(x) => x,
        _ => {
            r.bad("颜色");
            if flash {
                "#ffffff"
            } else {
                "#00ff00"
            }
        }
    }
    .into()
}
fn crosshair(r: &mut Reader, c: &mut Crosshair) {
    c.on = r.get("crosshair_enabled", false);
    c.shape = r.choice(
        "crosshair_style",
        CrosshairShape::Cross,
        &[("crosshair", "cross"), ("t_shape", "t")],
    );
    c.motion = r.choice("crosshair_animation", CrosshairMotion::None, &[]);
    c.on_kill = r.choice("crosshair_kill_effect", CrosshairKill::None, &[]);
    c.dot = r.get("crosshair_dot", false);
    c.gap = r.bounded("crosshair_gap", 0., 20., 0.);
    c.thickness = r.bounded("crosshair_thickness", 1., 10., 2.);
    c.outline = r.bounded("crosshair_outline", 0., 4., 0.);
    let size = r.bounded("crosshair_size", 1., 500., 20.);
    c.size = match c.shape {
        CrosshairShape::Cross | CrosshairShape::T => ((size / 2.).floor() - c.gap).max(0.),
        CrosshairShape::Dot => size,
        CrosshairShape::Circle => (size / 2.).floor().max(5.),
        CrosshairShape::Custom => size,
    };
    // 新版这两种的大小看 thickness：点是直径，自己画的是一格多大
    match c.shape {
        CrosshairShape::Dot => c.thickness = ((size / 4.).floor().max(2.) * 2.).min(100.),
        CrosshairShape::Custom => c.thickness = (size / 15.).max(1.),
        _ => (),
    }
    c.opacity = r.bounded("crosshair_alpha", 0., 255., 255.) / 255.;
    c.color = rgb(r, "crosshair_color", false);
    if let Some(v) = r.opt("crosshair_color_custom", None) {
        if color(v.trim()) {
            c.color = v.trim().to_ascii_lowercase()
        } else {
            r.bad("自定义颜色")
        }
    }
    let points = r.get::<Vec<Value>>("crosshair_custom_data", vec![]);
    if !points.is_empty() {
        let mut grid = [[b'0'; 30]; 30];
        for point in points {
            match <[usize; 2]>::deserialize(point) {
                Ok([x, y]) if x < 30 && y < 30 => grid[y][x] = b'1',
                _ => r.bad("准心坐标"),
            }
        }
        c.custom = grid
            .into_iter()
            .map(|row| String::from_utf8(row.into()).unwrap())
            .collect();
    }
    c.reset = r.get("crosshair_reset_enabled", false);
    c.reset_key = r.text("crosshair_reset_attack_key", "mouse1");
    c.reset_second = r.get("crosshair_reset_secondary_enabled", false);
    c.reset_second_key = r.text("crosshair_reset_secondary_key", "mouse2");
}

fn flash(r: &mut Reader, f: &mut Flash) {
    f.on = r.get("flash_enabled", false);
    f.color = rgb(r, "flash_bg_color", true);
    f.opacity = r.bounded("flash_max_opacity", 0., 1., 0.75);
    f.style = r.choice("flash_style", FlashStyle::Standard, &[]);
    f.fade_in = r.get("flash_fade_in_enabled", true);
    f.fade_out = r.get("flash_fade_out_enabled", true);
    let image = r.value("flash_image_style");
    f.image = style(r, image);
    f.image_opacity = r.bounded("flash_image_opacity", 0., 1., 0.5);
    let mut p = r.get("flash_image_position", [0.5f32; 2]);
    let mut wh = r.get("flash_image_size", [0.3f32; 2]);
    if !p.iter().all(|x| (0.0..=1.).contains(x)) {
        r.bad("图片位置");
        p = [0.5; 2];
    }
    if !wh.iter().all(|x| *x > 0. && *x <= 1.) {
        r.bad("图片尺寸");
        wh = [0.3; 2];
    }
    // 按发行版 EXE 的中心吸附、径向校正及边界限制。没有素材时用保存的尺寸估计。
    if p.iter().all(|x| (*x - 0.5).abs() < 0.05) {
        p = [0.5; 2];
    }
    let origin = |n: usize| (0.5 + (p[n] - 0.5) * 0.7 - wh[n] / 2.).clamp(0., 1. - wh[n]);
    f.image_rect = [origin(0), origin(1), wh[0], wh[1]];
    let fixed = &[("none", "fixed")];
    f.image_rotation = r.choice("flash_image_rotation", Rotation::Fixed, fixed);
    f.sound_rotation = r.choice("flash_audio_rotation", Rotation::Fixed, fixed);
    f.sound = r.get("flash_audio_enabled", false);
    let sound = r.value("flash_audio_style");
    f.sound_style = style(r, sound);
    f.sound_volume = r.bounded("flash_audio_volume", 0., 1., 1.);
    f.sound_stop = r.get("flash_audio_auto_stop", true);
}

fn mag_key(k: String) -> String {
    match k.as_str() {
        "Mouse3" => "mouse4".into(),
        "Mouse4" => "mouse5".into(),
        _ => k,
    }
}
fn magnifier(r: &mut Reader, m: &mut Magnifier) {
    m.on = r.get("magnifier_enabled", false);
    let v = r.obj("magnifier");
    m.hold_delay_ms = r.field(v, "debounce_time", 150).min(500);
    m.zoom = r.field(v, "zoom_factor", 2.);
    let old = r.field(v, "hotkey", "右键".to_string());
    m.key = mag_key(r.field(v, "primary_hotkey", old.clone()));
    let secondary = mag_key(r.field(v, "secondary_hotkey", old));
    m.second_key = (secondary != m.key).then_some(secondary);
    m.trigger = match r.field(v, "trigger_mode", "长按触发".to_string()).as_str() {
        "单击切换" | "toggle" => HoldOrToggle::Toggle,
        "长按触发" | "hold" => HoldOrToggle::Hold,
        _ => {
            r.bad("放大触发方式");
            HoldOrToggle::Hold
        }
    };
    let weapons = &v["weapon_settings"];
    for w in WEAPONS {
        if r.field(weapons, w.gsi, true) {
            m.weapons.push(w.id.into());
        }
    }
    if let Some(zoom) = v["zoom_settings"].as_object() {
        if let Some((_, entry)) = zoom.iter().find(|(k, _)| k.parse::<f32>() == Ok(m.zoom)) {
            m.offset = [
                r.field(entry, "x_offset", 0.),
                r.field(entry, "y_offset", 0.),
            ];
        }
    }
    m.sens_sync = r.field(v, "sensitivity_sync_enabled", false);
    m.base_sens = r.field(v, "base_sensitivity", 1.);
    m.sens_scale = r.field(v, "sensitivity_multiplier", 0.82);
    m.sync_key = r.field(v, "sync_trigger_key", "scrolllock".into());
}

pub(super) fn convert(r: &mut Reader, s: &mut Settings) {
    effects(r, &mut s.effects);
    icon(r, &mut s.kill_icon);
    crosshair(r, &mut s.crosshair);
    flash(r, &mut s.flash);
    magnifier(r, &mut s.magnifier);
}
