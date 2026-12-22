use model::{Settings, Shelf, SoundKind::*};
use std::collections::BTreeMap;

fn mapped<K: Ord>(map: &mut BTreeMap<K, String>, from: &str, to: Option<&str>) -> usize {
    let mut count = 0;
    map.retain(|_, v| {
        if v != from {
            return true;
        }
        count += 1;
        if let Some(s) = to {
            *v = s.into();
            true
        } else {
            false
        }
    });
    count
}

pub fn replace_style(s: &mut Settings, shelf: Shelf, from: &str, to: Option<&str>) -> usize {
    let to = to.filter(|v| !v.is_empty());
    if to == Some(from) {
        return 0;
    }
    let single = |v: &mut Option<String>| {
        if v.as_deref() != Some(from) {
            return 0;
        }
        *v = to.map(String::from);
        1
    };
    match shelf {
        Shelf::FlashImage => single(&mut s.flash.image),
        Shelf::Icon => {
            let i = &mut s.kill_icon;
            let mut n = single(&mut i.style);
            if let Some(look) = i.per_style.remove(from) {
                n += 1;
                if let Some(key) = to {
                    i.per_style.insert(key.into(), look);
                }
            }
            i.hidden.retain_mut(|v| {
                if v != from {
                    return true;
                }
                n += 1;
                if let Some(key) = to {
                    *v = key.into();
                    true
                } else {
                    false
                }
            });
            n
        }
        Shelf::Sound { kind } => {
            let (style, weapons) = match kind {
                Death => return single(&mut s.cues.death),
                Flash => return single(&mut s.flash.sound_style),
                Cue => return mapped(&mut s.cues.styles, from, to),
                Grenade => return mapped(&mut s.cues.grenades, from, to),
                Kill => (&mut s.kill_sound.style, &mut s.kill_sound.per_weapon),
                Voice => (&mut s.kill_voice.style, &mut s.kill_voice.per_weapon),
                Reload => (&mut s.reload_sound.style, &mut s.reload_sound.per_weapon),
                Switch => (&mut s.switch_sound.style, &mut s.switch_sound.per_weapon),
                Gun => (&mut s.gun_sound.style, &mut s.gun_sound.per_weapon),
            };
            // 分枪的空值表示静音，删除键会重新选中默认风格。
            single(style) + weapons.values_mut().map(single).sum::<usize>()
        }
    }
}
