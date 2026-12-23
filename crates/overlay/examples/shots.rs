//! 不开窗口，把 8 套特效、闪光、准心和图标画成图，人眼看。
//! `cargo run -p overlay --example shots -- 输出目录 [底图] [图标目录]`
use model::*;
use overlay::{
    shot::{Shot, Shots},
    Guide, Look, Menu, Show,
};
use std::path::{Path, PathBuf};

/// 盖在底图上，和游戏里看到的一样
fn save(s: &Shot, back: &image::RgbImage, to: &Path) {
    let back = image::imageops::thumbnail(back, s.w, s.h);
    let mut out = image::RgbImage::new(s.w, s.h);
    for ((o, p), b) in out
        .pixels_mut()
        .zip(s.bgra.chunks_exact(4))
        .zip(back.pixels())
    {
        for c in 0..3 {
            let v = u32::from(p[2 - c]) + u32::from(b.0[c]) * (255 - u32::from(p[3])) / 255;
            o.0[c] = v.min(255) as u8;
        }
    }
    out.save(to).unwrap();
}

fn main() {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let dir = args.first().expect("输出目录");
    std::fs::create_dir_all(dir).unwrap();
    let back = args.get(1).map_or_else(
        || image::RgbImage::from_pixel(16, 9, image::Rgb([72, 78, 84])),
        |p| image::open(p).unwrap().into_rgb8(),
    );
    let gray = image::RgbImage::from_pixel(16, 16, image::Rgb([96, 104, 108]));
    let s = Shots::new().unwrap();
    let size = [960, 540];
    let presets = [
        EffectPreset::ImpactSparks,
        EffectPreset::FrenzyKill,
        EffectPreset::BlueStorm,
        EffectPreset::NeonPulse,
        EffectPreset::ToxicSurge,
        EffectPreset::AmberOverdrive,
        EffectPreset::FrostShock,
        EffectPreset::LiteCompetitive,
    ];
    for (i, preset) in presets.into_iter().enumerate() {
        let mut l = Look::default();
        l.effects.preset = preset;
        for (n, at) in [(1, 0.15), (5, 0.2)] {
            let shot = s.fx(&l, size, Some(n), false, at).unwrap();
            save(&shot, &back, &dir.join(format!("fx{i}-{n}.png")));
        }
    }
    let styles = [
        FlashStyle::Standard,
        FlashStyle::Blur,
        FlashStyle::Rainbow,
        FlashStyle::Wave,
        FlashStyle::Flicker,
        FlashStyle::Spiral,
        FlashStyle::Particles,
        FlashStyle::Pulse,
        FlashStyle::Halo,
    ];
    for (i, style) in styles.into_iter().enumerate() {
        let mut l = Look::default();
        l.flash.on = true;
        l.flash.style = style;
        let shot = s.fx(&l, size, None, true, 0.7).unwrap();
        save(&shot, &back, &dir.join(format!("flash{i}.png")));
    }

    let mut shapes = vec![];
    for shape in [
        CrosshairShape::Cross,
        CrosshairShape::T,
        CrosshairShape::Circle,
        CrosshairShape::Dot,
        CrosshairShape::Custom,
    ] {
        let mut l = Look::default();
        l.crosshair.shape = shape;
        if shape == CrosshairShape::Dot {
            l.crosshair.thickness = 6.0;
        }
        l.crosshair.custom = ["01010", "11111", "11111", "01110", "00100"]
            .map(String::from)
            .into();
        shapes.push((l, None));
    }
    let mut half = Look::default();
    half.crosshair.opacity = 0.5;
    half.crosshair.gap = 0.0;
    shapes.push((half, None));
    for on_kill in [
        CrosshairKill::Pulse,
        CrosshairKill::Explosion,
        CrosshairKill::Rotate,
        CrosshairKill::Shake,
        CrosshairKill::XFlash,
        CrosshairKill::RainbowWave,
        CrosshairKill::Shatter,
        CrosshairKill::MultiPulse,
        CrosshairKill::NeonWave,
        CrosshairKill::XOverlay,
    ] {
        let mut l = Look::default();
        l.crosshair.on_kill = on_kill;
        shapes.push((l, Some(0.2)));
    }
    // 只裁中间 96 像素，放大 4 倍，一行 8 个
    let mut sheet = image::RgbImage::new(8 * 392, 2 * 392);
    for (i, (l, killed)) in shapes.iter().enumerate() {
        let one = dir.join("one.png");
        save(&s.cross(l, *killed).unwrap(), &gray, &one);
        let im = image::open(&one).unwrap().into_rgb8();
        let c = image::imageops::crop_imm(&im, 208, 208, 96, 96).to_image();
        let c = image::imageops::resize(&c, 384, 384, image::imageops::FilterType::Nearest);
        let (x, y) = (i % 8 * 392, i / 8 * 392);
        image::imageops::replace(&mut sheet, &c, x as i64, y as i64);
        std::fs::remove_file(one).unwrap();
    }
    sheet.save(dir.join("cross.png")).unwrap();

    let screen = [1920, 1080];
    let hint = Show::Hint {
        text: "已换成「热血五杀」这一套".into(),
        corner: Corner::BottomRight,
    };
    let menu = Show::Menu(Some(Menu {
        title: "炼狱小镇 · 去哪个点".into(),
        items: [
            "A 点烟雾",
            "香蕉道火",
            "中路闪",
            "很长很长很长的一个瞄点名字放不下了怎么办",
        ]
        .map(String::from)
        .into(),
        foot: "按数字选，0 返回，Esc 关闭".into(),
        opacity: 0.9,
    }));
    let picture = args.get(1).cloned().unwrap_or_default();
    let guide = Show::Guide(Some(Guide {
        title: "A 点烟雾".into(),
        images: [picture.clone(), picture],
        opacity: 0.95,
        scale: 1.0,
        ms: 5000,
        ..Default::default()
    }));
    for (name, show) in [("hint", hint), ("menu", menu), ("guide", guide)] {
        let shot = s.card(show, screen).unwrap();
        save(&shot, &gray, &dir.join(format!("card-{name}.png")));
    }

    for (n, hs, at) in [
        (1, false, 0.05),
        (2, true, 0.12),
        (3, false, 0.4),
        (4, true, 1.7),
        (5, false, 0.3),
        (5, true, 0.9),
    ] {
        let mut l = Look::default();
        l.icon.on = true;
        l.effects.preset = presets[n as usize];
        let shot = s.icon(&l, 1080, n, hs, at).unwrap().unwrap();
        save(&shot, &back, &dir.join(format!("blade{n}-{hs}.png")));
    }
    if let Some(icons) = args.get(2) {
        let l = Look {
            icon: KillIcon {
                on: true,
                style: Some("x".into()),
                ..Default::default()
            },
            icon_dir: Some(icons.clone()),
            ..Default::default()
        };
        for n in 1..=5 {
            match s.icon(&l, 1080, n, false, 0.5).unwrap() {
                Some(shot) => save(&shot, &gray, &dir.join(format!("icon{n}.png"))),
                None => println!("第 {n} 档没有图"),
            }
        }
    }
}
