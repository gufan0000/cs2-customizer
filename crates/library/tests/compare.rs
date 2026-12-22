use library::{Library, Want};
use model::{Cue, SoundKind::*};
use std::{collections::BTreeSet, env, fs, path::PathBuf, process::Command, time::Instant};

#[test]
#[ignore = "requires FANPAI_PY and FANPAI_ROOTS"]
fn compare_audio_manager() {
    let temp = env::temp_dir().join(format!("library-compare-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    for root in env::split_paths(&env::var_os("FANPAI_ROOTS").unwrap()) {
        assert!(root.is_dir());
        let start = Instant::now();
        let lib = Library::scan(std::slice::from_ref(&root));
        let elapsed = start.elapsed();
        let summary = lib.summary();
        let out = Command::new("python")
            .args(["-B", "tests/compare.py"])
            .arg(&root)
            .env("FANPAI_CONFIG_DIR", &temp)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        type Row = (model::SoundKind, String, String, String, u32, Vec<PathBuf>);
        let rows: Vec<Row> = serde_json::from_slice(&out.stdout).unwrap();
        let mut expected = BTreeSet::new();
        let mut count = 0;
        for (k, style, weapon, c, n, paths) in rows {
            expected.insert((k, style.clone(), weapon.clone()));
            let style = style.as_str();
            let weapon = weapon.as_str();
            let w = (!weapon.is_empty()).then_some(weapon);
            let mut picks = [0, 0];
            for p in &paths {
                let headshot = p
                    .file_stem()
                    .unwrap()
                    .to_string_lossy()
                    .contains("headshot");
                let want = match k {
                    Kill => Want::Kill {
                        style,
                        weapon: w,
                        streak: n,
                        headshot,
                    },
                    Voice => Want::Voice {
                        style,
                        weapon: w,
                        streak: n,
                        headshot,
                    },
                    Gun => Want::Gun { style, weapon },
                    Switch => Want::Switch { style, weapon },
                    Reload => Want::Reload { style, weapon },
                    Grenade => Want::Grenade { style, weapon },
                    Death => Want::Death { style },
                    Cue => Want::Cue {
                        style,
                        cue: serde_json::from_value::<Cue>(c.clone().into()).unwrap(),
                    },
                    Flash => unreachable!(),
                };
                let pick = &mut picks[headshot as usize];
                assert_eq!(lib.resolve(&want, *pick), Some(p.as_path()), "{want:?}");
                *pick += 1;
                count += 1;
            }
            if k == Cue && paths.is_empty() {
                assert!(lib
                    .resolve(
                        &Want::Cue {
                            style,
                            cue: serde_json::from_value(c.into()).unwrap()
                        },
                        0
                    )
                    .is_none())
            }
        }
        let actual: BTreeSet<_> = summary
            .sounds
            .iter()
            .filter(|p| p.kind != Flash)
            .map(|p| (p.kind, p.name.clone(), p.weapon.clone().unwrap_or_default()))
            .collect();
        println!(
            "{elapsed:?}, {} packs, {count} file choices, {} icons, {} image styles",
            actual.len(),
            summary.icons.len(),
            summary.flash_images.len()
        );
        assert_eq!(actual, expected);
    }
    fs::remove_dir_all(temp).unwrap();
}
