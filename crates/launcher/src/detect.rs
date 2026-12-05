//! Recherche de l'installation de Dead Space 2 : emplacements connus d'abord
//! (EA, bibliothèques Steam), puis parcours des disques durs.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::game::{is_game_dir, GAME_EXE};

/// Profondeur maximale de dossiers explorée depuis la racine d'un disque.
/// Garde de la marge pour les jeux rangés profondément (`D:\Jeux\PC\EA\Dead Space 2` est à 4).
const SCAN_DEPTH: usize = 8;

pub fn find_game() -> Option<PathBuf> {
    known_locations().into_iter().find(|dir| is_game_dir(dir)).or_else(scan_drives)
}

fn known_locations() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = [
        r"SOFTWARE\WOW6432Node\EA Games\Dead Space 2",
        r"SOFTWARE\WOW6432Node\Electronic Arts\Dead Space 2",
        r"SOFTWARE\EA Games\Dead Space 2",
    ]
    .into_iter()
    .filter_map(|key| registry_string(key, "Install Dir"))
    .map(PathBuf::from)
    .collect();

    if let Some(steam) = registry_string(r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath") {
        let steam = PathBuf::from(steam);
        let vdf = std::fs::read_to_string(steam.join(r"steamapps\libraryfolders.vdf")).unwrap_or_default();
        let libraries = std::iter::once(steam).chain(steam_libraries(&vdf));
        dirs.extend(libraries.map(|lib| lib.join(r"steamapps\common\Dead Space 2")));
    }
    dirs
}

/// Extrait les lignes `"path"  "D:\\SteamLibrary"` de `libraryfolders.vdf`.
fn steam_libraries(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .map(str::trim)
        .filter(|line| line.starts_with("\"path\""))
        .filter_map(|line| line.trim_end_matches('"').rsplit('"').next())
        .map(|path| PathBuf::from(path.replace("\\\\", "\\")))
        .collect()
}

fn registry_string(key: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn fixed_drives() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const DRIVE_FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|root| {
            let wide: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
            unsafe { GetDriveTypeW(wide.as_ptr()) == DRIVE_FIXED }
        })
        .map(PathBuf::from)
        .collect()
}

/// Dossiers qui ne contiennent jamais de jeu installé et coûtent cher à parcourir.
fn skipped(name: &str) -> bool {
    const SKIP: &[&str] = &[
        "windows",
        "programdata",
        "appdata",
        "system volume information",
        "recovery",
        "perflogs",
        "node_modules",
        "winsxs",
        "msocache",
        "intel",
        "amd",
        "nvidia",
    ];
    name.starts_with(['.', '$']) || SKIP.iter().any(|s| name.eq_ignore_ascii_case(s))
}

/// Un parcours par disque, en parallèle ; le premier qui trouve le jeu arrête les autres.
fn scan_drives() -> Option<PathBuf> {
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let searches: Vec<_> = fixed_drives()
            .into_iter()
            .map(|drive| {
                let stop = &stop;
                scope.spawn(move || {
                    let found = scan(vec![drive], SCAN_DEPTH, stop);
                    if found.is_some() {
                        stop.store(true, Ordering::Relaxed);
                    }
                    found
                })
            })
            .collect();
        searches.into_iter().find_map(|s| s.join().ok().flatten())
    })
}

/// Parcours en largeur : les installations peu profondes sont trouvées en premier.
fn scan(roots: Vec<PathBuf>, max_depth: usize, stop: &AtomicBool) -> Option<PathBuf> {
    let mut queue: VecDeque<(PathBuf, usize)> = roots.into_iter().map(|r| (r, 0)).collect();
    while let Some((dir, depth)) = queue.pop_front() {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            // Les jonctions et liens ne sont pas suivis (`file_type` ne les résout pas) : pas de boucle.
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if kind.is_file() && name.eq_ignore_ascii_case(GAME_EXE) {
                return Some(dir);
            }
            if kind.is_dir() && depth < max_depth && !skipped(&name) {
                queue.push_back((entry.path(), depth + 1));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steam_libraries() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}";
        assert_eq!(
            steam_libraries(vdf),
            [PathBuf::from(r"C:\Program Files (x86)\Steam"), PathBuf::from(r"D:\SteamLibrary")]
        );
    }

    #[test]
    fn scan_finds_nested_game_and_respects_depth() {
        let root = std::env::temp_dir().join(format!("dsmod-scan-{}", std::process::id()));
        let game = root.join(r"Games\Library\Dead Space 2");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(root.join(r"Windows\Dead Space 2")).unwrap();
        std::fs::write(root.join(r"Windows\Dead Space 2\deadspace2.exe"), b"").unwrap();
        std::fs::write(game.join("DeadSpace2.exe"), b"").unwrap();

        let go = AtomicBool::new(false);
        assert_eq!(scan(vec![root.clone()], 3, &go), Some(game.clone()));
        assert_eq!(scan(vec![root.clone()], 2, &go), None);
        assert_eq!(scan(vec![root.clone()], 3, &AtomicBool::new(true)), None);

        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(test)]
mod machine {
    /// Recherche sur la vraie machine : `cargo test -p dsmod-launcher -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn find_game_on_this_machine() {
        let start = std::time::Instant::now();
        let found = super::find_game();
        println!("trouvé : {found:?} en {:.1?}", start.elapsed());
    }
}
