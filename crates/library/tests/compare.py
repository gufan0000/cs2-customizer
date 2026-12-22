"""Read-only AudioManager reference for the ignored Rust comparison test."""
import json
import os
from pathlib import Path
import sys
from threading import Lock
from types import ModuleType

sys.path.insert(0, os.environ["FANPAI_PY"])
sys.modules["pygame"] = ModuleType("pygame")
from core.audio.audio_manager import AudioManager

root = Path(sys.argv[1])
mgr = AudioManager.__new__(AudioManager)
for attr, folder in dict(weapon_sounds="weapon_kill_sounds", weapon_voices="weapon_kill_voices",
                         death_sounds="death").items():
    setattr(mgr, attr + "_dir", str(root / "audio" / folder))
for key in ("kill_sounds", "kill_voices", "gun_sounds", "switch_weapons", "reload_sounds",
            "grenade_sounds", "round_sounds", "c4_sounds", "health_warning"):
    setattr(mgr, key + "_dir", str(root / "audio" / key))
mgr._scan_audio_styles()
mgr._lock = Lock()
mgr._alias = mgr._unload_other_styles_for_gun = mgr.ensure_styles_scanned = lambda *a, **kw: None
loaded = []
mgr.load_sound = lambda key, path, *a, **kw: loaded.append(path) is None
rows = []

def record(kind, style, weapon="", cue="", n=0):
    w = {"weapon_usp_silencer": "usp", "smoke": "smokegrenade"}.get(weapon, weapon.removeprefix("weapon_"))
    rows.append([kind, style, w, cue, n, loaded.copy()])
    loaded.clear()

for kind, groups, fn in [
    ("gun", mgr.gun_sound_styles, mgr.load_gun_sound),
    ("switch", mgr.switch_weapon_styles, mgr.load_switch_weapon_sound),
    ("reload", mgr.reload_styles, mgr.load_reload_sound),
    ("grenade", mgr.grenade_sound_styles, mgr.load_grenade_sound),
]:
    for weapon, styles in groups.items():
        for style in styles:
            fn(weapon, style)
            record(kind, style, weapon)
for style in mgr.death_sound_styles:
    mgr.load_death_sound(style)
    record("death", style)
for style in mgr.health_warning_styles:
    mgr.load_health_warning_sound(style)
    record("cue", style, cue="lowHealth")
for style in mgr.c4_sound_styles:
    for event in ("planted", "defused", "exploded"):
        mgr.load_c4_sound(style, event)
        record("cue", style, cue="bomb" + event.title())
for event, styles in mgr.scan_round_sound_styles().items():
    for style in styles:
        mgr.load_round_sound(event, style)
        cue = {"start":"roundStart","win":"roundWin","lose":"roundLose","action":"roundAction",
               "match_start":"matchStart","match_end":"matchEnd"}.get(event, event)
        record("cue", style, cue=cue)
for kind, generic, specific in [("kill", mgr.kill_sound_styles, mgr.weapon_kill_sound_styles),
                                ("voice", mgr.kill_voice_styles, mgr.weapon_kill_voice_styles)]:
    for w, styles in {"":generic, **specific}.items():
        for style in styles:
            for n in range(1, 6):
                if kind == "kill":
                    if w:
                        mgr.load_kill_sound_for_weapon(w, style, True, n)
                    else:
                        mgr.load_kill_sound(style, True, n)
                elif w:
                    mgr.load_kill_voice_for_weapon(w, style, n, True)
                else:
                    mgr.load_kill_voice(style, True, n)
                record(kind, style, w, n=n)
print(json.dumps(rows))
