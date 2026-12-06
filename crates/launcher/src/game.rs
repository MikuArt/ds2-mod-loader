//! Opérations sur le dossier du jeu : DLL, mods, lancement.

use std::path::{Path, PathBuf};

use dsmod_core::config::{Config, ModEntry, CHAIN_DLL_NAME};

use crate::error::{AppError, AppResult};

pub const GAME_EXE: &str = "deadspace2.exe";
/// Dossier du jeu où le launcher copie les `.tpf` ajoutés.
pub const MODS_DIR: &str = "dsmods";
const DLL_NAME: &str = "d3d9.dll";

static PROXY_DLL: &[u8] = include_bytes!(env!("DSMOD_PROXY_DLL"));
/// Chaîne présente dans notre DLL, qui la distingue d'une autre d3d9.dll (ReShade, ENB…).
const PROXY_MARKER: &[u8] = b"dsmod.json";

pub fn is_game_dir(dir: &Path) -> bool {
    dir.join(GAME_EXE).is_file()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DllStatus {
    Missing,
    Installed,
    Outdated,
    /// Une d3d9.dll qui n'est pas la nôtre (ReShade, ENB…) : l'activation des mods
    /// la renomme en `CHAIN_DLL_NAME` pour qu'elle tourne après eux.
    Foreign,
}

pub fn dll_status(dir: &Path) -> DllStatus {
    let Ok(current) = std::fs::read(dir.join(DLL_NAME)) else {
        return DllStatus::Missing;
    };
    if current == PROXY_DLL {
        DllStatus::Installed
    } else if current.windows(PROXY_MARKER.len()).any(|w| w == PROXY_MARKER) {
        DllStatus::Outdated
    } else {
        DllStatus::Foreign
    }
}

/// Vrai si une autre d3d9.dll est chargée après les mods.
pub fn is_chained(dir: &Path) -> bool {
    dir.join(CHAIN_DLL_NAME).is_file()
}

/// Installe la DLL des mods. Une autre d3d9.dll déjà présente est renommée en
/// `CHAIN_DLL_NAME` : la nôtre la charge, et `uninstall_dll` la remet en place.
/// Une ancienne `CHAIN_DLL_NAME` (version précédente de ReShade…) est gardée en `.bak`.
pub fn install_dll(dir: &Path) -> AppResult<()> {
    let install_error = |e: std::io::Error| AppError::DllInstall { detail: e.to_string() };
    match dll_status(dir) {
        DllStatus::Installed => return Ok(()),
        DllStatus::Missing | DllStatus::Outdated => {}
        DllStatus::Foreign => {
            let chain = dir.join(CHAIN_DLL_NAME);
            if chain.exists() {
                std::fs::rename(&chain, dir.join(format!("{CHAIN_DLL_NAME}.bak"))).map_err(install_error)?;
            }
            std::fs::rename(dir.join(DLL_NAME), &chain).map_err(install_error)?;
        }
    }
    std::fs::write(dir.join(DLL_NAME), PROXY_DLL).map_err(install_error)
}

/// Retire la DLL des mods et remet en place l'autre d3d9.dll qu'elle chargeait.
pub fn uninstall_dll(dir: &Path) -> AppResult<()> {
    let remove_error = |e: std::io::Error| AppError::DllRemove { detail: e.to_string() };
    match dll_status(dir) {
        DllStatus::Foreign => return Err(AppError::NotOurDll),
        DllStatus::Missing => {}
        DllStatus::Installed | DllStatus::Outdated => std::fs::remove_file(dir.join(DLL_NAME)).map_err(remove_error)?,
    }
    if is_chained(dir) {
        std::fs::rename(dir.join(CHAIN_DLL_NAME), dir.join(DLL_NAME)).map_err(remove_error)?;
    }
    Ok(())
}

/// Ajoute des `.tpf` à la fin de la liste. Ceux qui sont hors du dossier du jeu
/// y sont copiés dans `dsmods/`, pour que la configuration ne dépende pas de leur
/// emplacement d'origine. Retourne une erreur par fichier refusé.
pub fn add_mods(dir: &Path, config: &mut Config, files: &[PathBuf]) -> Vec<AppError> {
    let mut errors = Vec::new();
    for file in files {
        let Some(name) = file.file_name() else { continue };
        let relative = match file.strip_prefix(dir) {
            Ok(inside) => inside.to_path_buf(),
            Err(_) => match copy_into_mods_dir(dir, file) {
                Ok(target) => target,
                Err(e) => {
                    errors.push(AppError::CopyFailed {
                        file: name.to_string_lossy().into_owned(),
                        detail: e.to_string(),
                    });
                    continue;
                }
            },
        };
        let mods = config.active_mods_mut();
        if !mods.iter().any(|m| m.path == relative) {
            mods.push(ModEntry { path: relative, enabled: true });
        }
    }
    errors
}

/// Copie `file` dans `dsmods/`. Les profils partagent ce dossier : un fichier
/// différent du même nom y reçoit un nom libre (`nom (2).tpf`) au lieu de l'écraser.
fn copy_into_mods_dir(dir: &Path, file: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir.join(MODS_DIR))?;
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = file.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let source = std::fs::read(file)?;
    for n in 1.. {
        let name = if n == 1 { format!("{stem}{ext}") } else { format!("{stem} ({n}){ext}") };
        let target = Path::new(MODS_DIR).join(name);
        match std::fs::read(dir.join(&target)) {
            Ok(existing) if existing == source => return Ok(target),
            Ok(_) => continue,
            Err(_) => {
                std::fs::write(dir.join(&target), &source)?;
                return Ok(target);
            }
        }
    }
    unreachable!()
}

/// Supprime du disque les copies faites par `add_mods` qui ne servent plus à aucun profil.
pub fn delete_removed_copies(dir: &Path, before: &Config, after: &Config) {
    for old in before.all_mods() {
        let kept = after.all_mods().any(|m| m.path == old.path);
        if !kept && old.path.starts_with(MODS_DIR) {
            let _ = std::fs::remove_file(dir.join(&old.path));
        }
    }
}

pub fn launch(dir: &Path) -> AppResult<()> {
    install_dll(dir)?;
    std::process::Command::new(dir.join(GAME_EXE))
        .current_dir(dir)
        .spawn()
        .map(drop)
        .map_err(|e| AppError::Launch { detail: e.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_then_remove_mods() {
        let root = std::env::temp_dir().join(format!("dsmod-test-{}", std::process::id()));
        let game = root.join("game");
        let outside = root.join("downloads");
        std::fs::create_dir_all(game.join("texmod")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(game.join("texmod/inside.tpf"), b"a").unwrap();
        std::fs::write(outside.join("outside.tpf"), b"b").unwrap();

        let mut config = Config::default();
        let files = [game.join("texmod/inside.tpf"), outside.join("outside.tpf")];
        assert!(add_mods(&game, &mut config, &files).is_empty());
        assert!(add_mods(&game, &mut config, &files).is_empty()); // pas de doublon
        let paths: Vec<_> = config.active_mods().iter().map(|m| m.path.clone()).collect();
        assert_eq!(paths, [PathBuf::from("texmod/inside.tpf"), Path::new(MODS_DIR).join("outside.tpf")]);
        assert!(game.join(MODS_DIR).join("outside.tpf").is_file());

        // Un autre profil utilise la même copie : la retirer du premier la conserve.
        let before = config.clone();
        config.create_profile("Autre", true).unwrap();
        config.select_profile(0).unwrap();
        config.active_mods_mut().clear();
        delete_removed_copies(&game, &before, &config);
        assert!(game.join(MODS_DIR).join("outside.tpf").is_file());

        // Plus aucun profil ne l'utilise : seule la copie faite par le launcher est supprimée.
        delete_removed_copies(&game, &config, &Config::default());
        assert!(!game.join(MODS_DIR).join("outside.tpf").exists());
        assert!(game.join("texmod/inside.tpf").is_file());
        assert!(outside.join("outside.tpf").is_file());

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn same_name_different_pack_is_not_overwritten() {
        let root = std::env::temp_dir().join(format!("dsmod-names-{}", std::process::id()));
        let game = root.join("game");
        std::fs::create_dir_all(&game).unwrap();
        for (folder, content) in [("a", "premier"), ("b", "second")] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
            std::fs::write(root.join(folder).join("pack.tpf"), content).unwrap();
        }

        let mut config = Config::default();
        add_mods(&game, &mut config, &[root.join("a/pack.tpf"), root.join("b/pack.tpf")]);
        let paths: Vec<_> = config.active_mods().iter().map(|m| m.path.clone()).collect();
        assert_eq!(paths, [Path::new(MODS_DIR).join("pack.tpf"), Path::new(MODS_DIR).join("pack (2).tpf")]);
        assert_eq!(std::fs::read_to_string(game.join(&paths[0])).unwrap(), "premier");
        assert_eq!(std::fs::read_to_string(game.join(&paths[1])).unwrap(), "second");

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn foreign_dll_is_chained_then_restored() {
        let game = std::env::temp_dir().join(format!("dsmod-dll-{}", std::process::id()));
        std::fs::create_dir_all(&game).unwrap();
        let read = |name: &str| std::fs::read(game.join(name)).ok();

        assert_eq!(dll_status(&game), DllStatus::Missing);
        install_dll(&game).unwrap();
        assert_eq!(dll_status(&game), DllStatus::Installed);
        uninstall_dll(&game).unwrap();
        assert_eq!(dll_status(&game), DllStatus::Missing);

        // ReShade installé : activer les mods le renomme, désactiver le remet.
        std::fs::write(game.join(DLL_NAME), b"ReShade").unwrap();
        assert_eq!(dll_status(&game), DllStatus::Foreign);
        assert!(uninstall_dll(&game).is_err());
        install_dll(&game).unwrap();
        assert_eq!(dll_status(&game), DllStatus::Installed);
        assert_eq!(read(CHAIN_DLL_NAME).as_deref(), Some(&b"ReShade"[..]));
        uninstall_dll(&game).unwrap();
        assert_eq!(read(DLL_NAME).as_deref(), Some(&b"ReShade"[..]));
        assert!(!is_chained(&game));

        // ReShade mis à jour par-dessus la DLL des mods : la nouvelle version prend la place.
        install_dll(&game).unwrap();
        std::fs::write(game.join(DLL_NAME), b"ReShade 2").unwrap();
        install_dll(&game).unwrap();
        assert_eq!(read(CHAIN_DLL_NAME).as_deref(), Some(&b"ReShade 2"[..]));
        assert_eq!(read(&format!("{CHAIN_DLL_NAME}.bak")).as_deref(), Some(&b"ReShade"[..]));

        std::fs::remove_dir_all(&game).unwrap();
    }
}
