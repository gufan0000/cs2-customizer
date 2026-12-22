use cfg::{compile, sharecode};
use model::{Settings, ViewPreset};
use serde_json::{json, Value};
use std::process::{Command, Stdio};

#[test]
#[ignore = "需要旧版 Python 源码"]
fn compare() {
    let mut cases = vec![];
    let mut s = Settings::default();
    for port in 3100..3104 {
        match port {
            3101 => {
                s.crosshair.reset = true;
                s.crosshair.reset_second = true;
            }
            3102 => {
                s.viewmodel.on = true;
                s.viewmodel.cycle_key = Some("CAPSLOCK".into());
                s.viewmodel.presets = vec![
                    ViewPreset {
                        name: "测试".into(),
                        key: Some("F3".into()),
                        ..Default::default()
                    },
                    ViewPreset::default(),
                ];
                s.magnifier.on = true;
                s.magnifier.sens_sync = true;
                s.magnifier.base_sens = 1.75;
            }
            3103 => {
                s.hud.on = true;
                s.hud.base = 3;
                s.hud.keys.insert("2".into(), 7);
                s.hud.refresh_key = "a".into();
            }
            _ => {}
        }
        let files = compile(&s, port)
            .unwrap()
            .files
            .into_iter()
            .map(|f| (f.name, f.text))
            .collect::<std::collections::BTreeMap<_, _>>();
        cases.push(json!([s, port, files]));
    }
    let root =
        std::env::var("FANPAI_LEGACY").unwrap_or_else(|_| "H:/AIcoding/cs_py/cfg-fanpai".into());
    let mut child = Command::new("python")
        .args(["-B", "tests/tools/compare.py", &root])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &cases).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let fix: Value = serde_json::from_slice(&out.stdout).unwrap();
    for sample in fix["samples"].as_array().unwrap() {
        let code = sample["code"].as_str().unwrap();
        let c = sharecode::decode(code).unwrap();
        let x = &sample["crosshair"];
        assert_eq!(c.original_code().unwrap(), code);
        assert_eq!(x["version"], c.version);
        assert_eq!(x["style"], c.style);
        assert_eq!(x["red"], c.red);
        assert_eq!(x["green"], c.green);
        assert_eq!(x["blue"], c.blue);
        assert_eq!(x["alpha"], c.alpha);
        assert_eq!(x["followRecoil"], c.follow_recoil);
        assert_eq!(x["centerDotEnabled"], c.center_dot_enabled);
        assert_eq!(x["tStyleEnabled"], c.t_style_enabled);
        assert_eq!(x["splitDistance"], c.split_distance);
        for (k, v) in [
            ("gap", c.gap),
            ("length", c.length),
            ("thickness", c.thickness),
            ("innerSplitAlpha", c.inner_split_alpha),
            ("outerSplitAlpha", c.outer_split_alpha),
            ("splitSizeRatio", c.split_size_ratio),
        ] {
            assert_eq!(x[k].as_f64().unwrap() as f32, v)
        }
        if c.version != 1 {
            assert_eq!(sharecode::encode(&c).unwrap(), code);
            assert_eq!(x["screenHeight"], c.screen_height);
            assert_eq!(x["dynamicSpreadLimit"], c.dynamic_spread_limit);
        } else {
            let l = c.legacy.unwrap();
            assert_eq!(x["outline"].as_f64().unwrap() as f32, l.outline);
            assert_eq!(
                x["fixedCrosshairGap"].as_f64().unwrap() as f32,
                l.fixed_crosshair_gap
            );
            assert_eq!(x["color"], l.color);
            assert_eq!(x["deployedWeaponGapEnabled"], l.deployed_weapon_gap_enabled);
            assert_eq!(x["alphaEnabled"], l.alpha_enabled);
        }
        if c.version == 4 {
            assert_eq!(x["outlineMode"], c.outline_mode)
        } else {
            assert_eq!(x["outlineEnabled"], c.outline_mode != 0)
        }
    }
    for code in fix["invalid"].as_array().unwrap() {
        assert!(sharecode::decode(code.as_str().unwrap()).is_err())
    }
}
