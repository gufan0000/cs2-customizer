"""Run via cargo test -p cfg --test legacy -- --ignored --nocapture."""
import difflib
import json
import logging
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace, ModuleType


def compare(case):
    import cfg_utils
    from core.cfg_compiler import compile_all
    from core.hud.rule_compiler import write_runtime_cfg
    from core.magnifier_sensitivity import render_magnifier_runtime_cfg

    s, port, generated = case
    h, c, v, m = (s[key] for key in ("hud", "crosshair", "viewmodel", "magnifier"))
    old = SimpleNamespace(
        hud_rules_enabled=h["on"],
        hud_rules={"default_color": h["base"], "key_rules": {
            k: {"enabled": True, "color": value} for k, value in h["keys"].items()
        }},
        crosshair_reset_enabled=c["reset"],
        crosshair_reset_attack_key=c["resetKey"],
        crosshair_reset_secondary_enabled=c["resetSecond"],
        crosshair_reset_secondary_key=c["resetSecondKey"],
        viewmodel_presets=[dict(p, key=p["key"] or "") for p in v["presets"]] if v["on"] else [],
        viewmodel_cycle_key=v["cycleKey"],
        magnifier={"sensitivity_sync_enabled": m["on"] and m["sensSync"],
                   "sync_trigger_key": m["syncKey"]},
    )
    hud = Path(os.environ["FANPAI_CONFIG_DIR"]) / "hud.cfg"
    write_runtime_cfg(str(hud), h["base"])
    expected = {
        "gamestate_integration_fanpai.cfg": cfg_utils.build_cfg_content(port),
        "autoexec.cfg": cfg_utils.plan_autoexec(os.environ["FANPAI_CONFIG_DIR"])["after"],
        "fanpai_hud_runtime.cfg": hud.read_text(encoding="utf-8"),
        "fanpai_magnifier_runtime.cfg": render_magnifier_runtime_cfg(
            m["baseSens"], m["sensScale"], False),
        "fanpai.cfg": compile_all(old)[0],
    }
    assert expected.keys() == generated.keys()
    for filename, before in expected.items():
        after = generated[filename]
        if before == after:
            continue
        assert filename == "fanpai.cfg", (filename, before, after)
        print("port", port, file=sys.stderr)
        for line in difflib.unified_diff(before.splitlines(True), after.splitlines(True), n=0):
            print(line, end="", file=sys.stderr)
        # Only permit explicit compatibility stubs and the reduced movement proxy set.
        stubs = {'alias viewmodel_cycle ""'}
        stubs.update(f'alias fp_hud_slot_{i} "slot{i}"' for i in range(1, 10))
        movement = set()
        for key, action in dict(w="forward", s="back", a="left", d="right").items():
            if h["on"] and key == h["refreshKey"]:
                continue
            movement.add(f"bind {key} +fp_hud_{key}")
            for sign in "+-":
                prefix = f'alias {sign}fp_hud_{key} "{sign}{action}'
                stubs.add(prefix + '"')
                movement.add(prefix + '; exec fanpai_hud_runtime.cfg"')
        if not h["on"]:
            stubs.update(["// -- HUD Rules Begin (FanPai) --", "// -- HUD Rules End (FanPai) --", ""])
        assert [x for x in before.splitlines() if x not in movement and x] == [
            x for x in after.splitlines() if x not in stubs and x
        ]


if __name__ == "__main__":
    root = Path(sys.argv[1]).resolve()
    sys.path.insert(0, str(root))
    sys.stderr.reconfigure(encoding="utf-8")
    with tempfile.TemporaryDirectory() as tmp:
        os.environ.update(FANPAI_CONFIG_DIR=tmp, LOCALAPPDATA=tmp, FANPAI_LOG_DIR=tmp)
        logger = ModuleType("core.utils.logger")
        logger.get_logger = logging.getLogger
        sys.modules[logger.__name__] = logger
        for item in json.load(sys.stdin.buffer):
            compare(item)
        sys.stdout.buffer.write((root / "tests/fixtures/crosshair_sharecode_samples.json").read_bytes())
