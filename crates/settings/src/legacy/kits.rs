//! 旧版的「我的预设」和「按地图换预设」。旧的只记一部分设置，套用时并进当时的配置；
//! 新版的方案是整份的，所以并进搬家那一刻的配置再存。
use super::import_legacy;
use crate::Store;
use model::settings::Settings;
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

/// 预设能管的设置。别人分享来的预设里可能夹带别的，一律不要
const MAY: &[&str] = &[
    "hud_",
    "screen_",
    "grenade_",
    "c4_",
    "health_warning_",
    "round_",
    "crosshair_",
    "flash_",
    "viewmodel_",
    "magnifier",
];

fn apply(raw: &Value, bundle: &Value) -> Option<Settings> {
    let mut data = raw.clone();
    let items = bundle["items"].as_array().filter(|l| !l.is_empty())?;
    for (k, v) in items
        .iter()
        .filter_map(|i| i["payload"].as_object())
        .flatten()
    {
        if !MAY.iter().any(|p| k.starts_with(p)) {
            continue;
        }
        match (data.get_mut(k).and_then(Value::as_object_mut), v) {
            (Some(old), Value::Object(new)) => {
                old.extend(new.iter().map(|(k, v)| (k.clone(), v.clone())))
            }
            _ => data[k] = v.clone(),
        }
    }
    let mut s = import_legacy(&data).0;
    s.general.onboarded = true;
    Some(s)
}

/// 存成新版的方案。返回搬了几份；读不懂的、放不下的跳过
pub fn import_kits(store: &mut Store, raw: &Value, legacy_dir: &Path) -> usize {
    let mut done = 0;
    let mut maps = BTreeMap::new();
    for (map, rule) in raw["map_preset_rules"].as_object().into_iter().flatten() {
        let name = map.strip_prefix("de_").unwrap_or(map);
        let kit = apply(raw, &rule["bundle"]).and_then(|s| {
            store
                .add_snapshot(&format!("{name}（旧版按地图换的）"), &s)
                .ok()
        });
        if let Some(kit) = kit {
            maps.insert(map.clone(), kit.id);
            done += 1;
        }
    }
    let files = fs::read_dir(legacy_dir.join("presets"))
        .into_iter()
        .flatten();
    let mut files: Vec<_> = files.flatten().map(|f| f.path()).collect();
    files.sort();
    for file in files {
        if file.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Some(v) = fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            continue;
        };
        let name = v["name"].as_str().unwrap_or("旧版的预设");
        if apply(raw, &v["bundle"]).is_some_and(|s| store.add_snapshot(name, &s).is_ok()) {
            done += 1;
        }
    }
    if !maps.is_empty() {
        let (rev, s) = store.get();
        let mut s = s.clone();
        s.map_kits.maps.extend(maps);
        let _ = store.set(rev, s);
    }
    done
}
