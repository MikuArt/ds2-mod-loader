//! Affiche le contenu d'un `.tpf` : `cargo run -p dsmod-core --example inspect -- chemin.tpf`

fn main() {
    let path = std::env::args_os().nth(1).expect("chemin du .tpf attendu");
    match dsmod_core::tpf::read_file(path.as_ref()) {
        Ok(pack) => {
            println!("{} textures, {} ignorées", pack.textures.len(), pack.skipped.len());
            for t in pack.textures.iter().take(10) {
                let magic = String::from_utf8_lossy(&t.data[..t.data.len().min(4)]);
                println!("  0x{:08X}  {:>9} o  {magic:?}  {}", t.hash, t.data.len(), t.name);
            }
            for s in pack.skipped.iter().take(10) {
                println!("  ignoré : {s}");
            }
        }
        Err(e) => println!("ERREUR : {e}"),
    }
}
