use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

const SHADERS: &[&str] = &[
    "terrain.vert",
    "terrain.frag",
    "water.frag",
    "lod.vert",
    "lod.frag",
    "depth.vert",
    "depth.frag",
    "sky.vert",
    "sky.frag",
    "box.vert",
    "box.frag",
    "sprite.vert",
    "sprite.frag",
    "fs_quad.vert",
    "volumetric.frag",
    "bloom_bright.frag",
    "bloom_blur.frag",
    "composite.frag",
    "ui.vert",
    "ui.frag",
];

fn find_compiler() -> (&'static str, bool) {
    if Command::new("glslc").arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
        return ("glslc", true);
    }
    if Command::new("glslangValidator").arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
        return ("glslangValidator", false);
    }
    panic!("Kein SPIR-V Shader-Compiler gefunden (benötigt `glslc` oder `glslangValidator`).");
}

fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR fehlt"));
    let (tool, is_glslc) = find_compiler();

    for name in SHADERS {
        let src = Path::new("shaders").join(name);
        println!("cargo:rerun-if-changed={}", src.display());
        let dst = out_dir.join(format!("{name}.spv"));

        let mut cmd = Command::new(tool);
        if is_glslc {
            cmd.arg("--target-env=vulkan1.2").arg("-O").arg(&src).arg("-o").arg(&dst);
        } else {
            cmd.arg("-V").arg("--target-env").arg("vulkan1.2").arg(&src).arg("-o").arg(&dst);
        }
        let status = cmd.status().unwrap_or_else(|e| panic!("Konnte `{tool}` nicht starten: {e}"));
        if !status.success() {
            panic!("Shader-Kompilierung fehlgeschlagen: {}", src.display());
        }
    }
}
