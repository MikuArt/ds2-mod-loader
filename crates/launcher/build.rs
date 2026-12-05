use std::path::Path;

fn main() {
    // Le launcher embarque la d3d9.dll 32 bits pour l'installer dans le dossier du jeu.
    let dll = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/i686-pc-windows-msvc/release/d3d9.dll");
    let dll = dll.canonicalize().unwrap_or_else(|_| {
        panic!(
            "d3d9.dll 32 bits introuvable ({}). Compiler d'abord : \
             cargo build --release -p d3d9-proxy --target i686-pc-windows-msvc",
            dll.display()
        )
    });
    println!("cargo:rerun-if-changed={}", dll.display());
    println!("cargo:rustc-env=DSMOD_PROXY_DLL={}", dll.display());

    tauri_build::build();
}
