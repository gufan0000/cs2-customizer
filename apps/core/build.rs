//! 图标、版本信息和高分屏声明写进程序
fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    tauri_winres::WindowsResource::new()
        .set_icon("../ui/src-tauri/icons/icon.ico")
        .set("ProductName", "CS2 Customizer")
        .set("FileDescription", "CS2 Customizer")
        .set_manifest_file("app.manifest")
        .compile()
        .expect("图标和版本信息没写进去");
}
