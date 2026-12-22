//! 着色器在编译期编好，运行时不用加载 d3dcompiler。
use std::{env, fs, path::PathBuf};
use windows::{
    core::{s, PCSTR},
    Win32::Graphics::Direct3D::{
        Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3},
        ID3DBlob,
    },
};

fn bytes(b: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(b.GetBufferPointer().cast(), b.GetBufferSize()) }
}

fn main() {
    println!("cargo:rerun-if-changed=shaders");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for name in ["fx", "dot", "pic"] {
        let src = fs::read(format!("shaders/{name}.hlsl")).unwrap();
        for (entry, target) in [(s!("vs"), s!("vs_5_0")), (s!("ps"), s!("ps_5_0"))] {
            let (mut code, mut err) = (None, None);
            let r = unsafe {
                D3DCompile(
                    src.as_ptr().cast(),
                    src.len(),
                    PCSTR::null(),
                    None,
                    None,
                    entry,
                    target,
                    D3DCOMPILE_OPTIMIZATION_LEVEL3,
                    0,
                    &mut code,
                    Some(&mut err),
                )
            };
            if r.is_err() {
                panic!(
                    "{name}: {}",
                    err.map_or(String::new(), |e| String::from_utf8_lossy(bytes(&e)).into())
                );
            }
            let stage = unsafe { entry.to_string() }.unwrap();
            fs::write(out.join(format!("{name}.{stage}")), bytes(&code.unwrap())).unwrap();
        }
    }
}
