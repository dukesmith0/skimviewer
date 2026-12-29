//! Compiles the shaders, so that the program starts fast and a mistake in them stops the build.

use std::path::Path;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_ENABLE_STRICTNESS, D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_WARNINGS_ARE_ERRORS, D3DCompile};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::core::PCSTR;

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the pointer and size describe memory that the blob owns.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

fn main() {
    println!("cargo::rerun-if-changed=src/shaders.hlsl");
    let source = std::fs::read("src/shaders.hlsl").expect("src/shaders.hlsl");
    let out = std::env::var("OUT_DIR").expect("set by cargo");
    for entry in ["surface_vs", "surface_ps", "id_ps", "layers_ps", "ghost_ps", "mesh_surface_ps", "mesh_id_ps", "mesh_layers_ps", "mesh_ghost_ps", "screen_vs", "blend_ps", "floor_ps", "inside_vs", "inside_ps", "cap_vs", "cap_ps", "cap_id_ps", "edge_vs", "edge_ps", "panel_vs", "panel_ps"] {
        let name = format!("{entry}\0");
        let target = if entry.ends_with("vs") { "vs_5_0\0" } else { "ps_5_0\0" };
        let (mut code, mut errors) = (None, None);
        // SAFETY: every pointer is to a live buffer, and both names end in a zero.
        let result = unsafe {
            D3DCompile(
                source.as_ptr().cast(),
                source.len(),
                PCSTR(c"shaders.hlsl".as_ptr().cast()),
                None,
                None,
                PCSTR(name.as_ptr()),
                PCSTR(target.as_ptr()),
                D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_WARNINGS_ARE_ERRORS,
                0,
                &mut code,
                Some(&mut errors),
            )
        };
        if let Err(e) = result {
            panic!("{entry}: {}", errors.as_ref().map_or(e.to_string(), |b| String::from_utf8_lossy(bytes(b)).into_owned()));
        }
        std::fs::write(Path::new(&out).join(entry).with_extension("cso"), bytes(code.as_ref().expect("compiled"))).expect("OUT_DIR");
    }
}
