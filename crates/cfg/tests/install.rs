use cfg::{apply, compile, inspect, plan, Output};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Game(PathBuf, PathBuf, Output);
impl Game {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "cfg-install-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let dir = root.join("game/csgo/cfg");
        fs::create_dir_all(&dir).unwrap();
        Self(root, dir, compile(&Default::default(), 3210).unwrap())
    }
}
impl Drop for Game {
    fn drop(&mut self) {
        assert_eq!(self.0.parent(), Some(std::env::temp_dir().as_path()));
        assert!(self
            .0
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("cfg-install-"));
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[test]
fn legacy_order_once_with_backup() {
    let g = Game::new();
    let auto = g.1.join("autoexec.cfg");
    let original =
        "\u{feff}  EXEC \"FanPai\" // mine\r\n// comment\nexec CS2Customizer.CFG\r\necho end";
    fs::write(&auto, original).unwrap();
    apply(&plan(&g.0, &g.2).unwrap()).unwrap();
    let moved = fs::read_to_string(&auto).unwrap();
    assert_eq!(moved,"\u{feff}// comment\nexec CS2Customizer.CFG\r\n// [FANPAI-AUTOEXEC-ORDERED]\r\n  EXEC \"FanPai\" // mine\r\necho end");
    assert_eq!(
        fs::read_to_string(g.1.join("autoexec.cfg.fanpai_bak")).unwrap(),
        original
    );
    for unchanged in [
        format!("{moved}\nexec cs2customizer"),
        "exec fanpai\n// exec cs2customizer\nalias a \"exec cs2customizer\"".into(),
        "exec cs2customizer\nexec fanpai.cfg".into(),
    ] {
        fs::write(&auto, &unchanged).unwrap();
        assert!(plan(&g.0, &g.2).unwrap().changes.is_empty());
    }
    fs::write(&auto, "echo ok;exec fanpai;exec cs2customizer").unwrap();
    apply(&plan(&g.0, &g.2).unwrap()).unwrap();
    assert_eq!(
        fs::read_to_string(auto).unwrap(),
        "echo ok;exec cs2customizer\n// [FANPAI-AUTOEXEC-ORDERED]\nexec fanpai"
    );
}
#[test]
fn r33_preview_backup() {
    for (bytes, extra) in [
        (
            &b"// \xd6\xd0\xce\xc4\r\nbind x test"[..],
            "\r\nexec fanpai.cfg",
        ),
        (b"// exec fanpai.cfg\r\n", "exec fanpai.cfg\r\n"),
        (b"echo \"exec fanpai.cfg\"", "\nexec fanpai.cfg"),
        (b"\xef\xbb\xbf", "exec fanpai.cfg\n"),
    ] {
        let g = Game::new();
        let auto = g.1.join("autoexec.cfg");
        let bak = g.1.join("autoexec.cfg.fanpai_bak");
        fs::write(&auto, bytes).unwrap();
        let mut preview = plan(&g.0, &g.2).unwrap();
        assert_eq!(preview.changes.len(), 5);
        assert_eq!(fs::read(&auto).unwrap(), bytes);
        preview.changes.retain(|c| c.path != auto);
        apply(&preview).unwrap();
        assert_eq!(fs::read(&auto).unwrap(), bytes);
        assert!(!bak.exists());
        apply(&plan(&g.0, &g.2).unwrap()).unwrap();
        assert_eq!(fs::read(&auto).unwrap(), [bytes, extra.as_bytes()].concat());
        assert_eq!(fs::read(&bak).unwrap(), bytes);
        assert!(plan(&g.0, &g.2).unwrap().changes.is_empty());
        assert!(inspect(&g.0, &g.2).is_empty());
        fs::write(&auto, "changed").unwrap();
        apply(&plan(&g.0, &g.2).unwrap()).unwrap();
        assert_eq!(fs::read(&bak).unwrap(), bytes);
    }
}
#[test]
fn r33_later_alias() {
    let g = Game::new();
    apply(&plan(&g.0, &g.2).unwrap()).unwrap();
    fs::write(g.1.join("autoexec.cfg"),"alias +quickrepos_attack ok\nEXEC \"fanpai\"; exec later.cfg\n// alias +fp_hud_w ignore\nalias -FP_HUD_A bad").unwrap();
    fs::write(g.1.join("later.cfg"), "exec nested").unwrap();
    fs::write(
        g.1.join("nested.cfg"),
        "alias \"+quickrepos_attack\" \"bad\"",
    )
    .unwrap();
    let issues = inspect(&g.0, &g.2);
    assert_eq!(issues.len(), 2, "{issues:?}");
    assert!(issues
        .iter()
        .any(|i| i.path.ends_with("nested.cfg") && i.message.contains("+quickrepos_attack")));
}
#[test]
fn wide_autoexec() {
    let g = Game::new();
    let auto = g.1.join("autoexec.cfg");
    let wide = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    fs::write(&auto, wide("\u{feff}// 测试\r\n")).unwrap();
    apply(&plan(&g.0, &g.2).unwrap()).unwrap();
    assert_eq!(
        fs::read(auto).unwrap(),
        wide("\u{feff}// 测试\r\nexec fanpai.cfg\r\n")
    );
}
#[test]
fn rollback_stale_preview() {
    let g = Game::new();
    let gsi = g.1.join("gamestate_integration_fanpai.cfg");
    fs::write(&gsi, b"\x91\x92").unwrap();
    let p = plan(&g.0, &g.2).unwrap();
    fs::write(g.1.join("autoexec.cfg"), "edit").unwrap();
    assert!(apply(&p).is_err());
    assert_eq!(fs::read(gsi).unwrap(), b"\x91\x92");
    assert_eq!(fs::read_dir(&g.1).unwrap().count(), 2);
    assert_eq!(fs::read(g.1.join("autoexec.cfg")).unwrap(), b"edit");
}
#[test]
fn readonly() {
    let g = Game::new();
    let path = g.1.join("autoexec.cfg");
    fs::write(&path, "mine").unwrap();
    let original = fs::metadata(&path).unwrap().permissions();
    let mut ro = original.clone();
    ro.set_readonly(true);
    let preview = plan(&g.0, &g.2).unwrap();
    fs::set_permissions(&path, ro).unwrap();
    let failed = apply(&preview).is_err()
        && plan(&g.0, &g.2).is_err()
        && fs::metadata(&path).unwrap().permissions().readonly();
    fs::set_permissions(&path, original).unwrap();
    assert!(failed);
    assert_eq!(fs::read_dir(&g.1).unwrap().count(), 1);
}
#[test]
fn removed_preset() {
    let g = Game::new();
    let path = g.1.join("fanpai.cfg");
    fs::write(
        &path,
        "alias viewmodel_57 \"bad\"\nalias viewmodel_cycle_57 \"bad\"\n",
    )
    .unwrap();
    apply(&plan(&g.0, &g.2).unwrap()).unwrap();
    assert!(fs::read_to_string(path)
        .unwrap()
        .ends_with("alias viewmodel_57 \"\"\nalias viewmodel_cycle_57 \"\"\n"));
    assert!(inspect(&g.0, &g.2).is_empty());
}
