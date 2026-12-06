//! Configuration partagée entre le launcher et la DLL, stockée dans le dossier du jeu.
//!
//! Le launcher gère plusieurs profils (listes de mods). Le champ `mods` du fichier
//! est toujours une copie de la liste du profil actif : c'est le seul que la DLL lit.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::tpf;

/// Nom du fichier de configuration, placé à côté de `d3d9.dll`.
pub const CONFIG_FILE_NAME: &str = "dsmod.json";
/// Autre `d3d9.dll` (ReShade, ENB…) renommée par le launcher : la DLL des mods la charge
/// à la place de celle de Windows, ce qui fait tourner les deux.
pub const CHAIN_DLL_NAME: &str = "d3d9_chain.dll";
pub const DEFAULT_PROFILE_NAME: &str = "Default";
pub const MAX_PROFILE_NAME_LEN: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError {
    NotFound,
    LastProfile,
    EmptyName,
    NameTooLong,
    NameTaken(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Liste du profil actif, lue par la DLL. Ordre de chargement : en cas de
    /// conflit, le dernier mod de la liste l'emporte.
    #[serde(default)]
    mods: Vec<ModEntry>,
    #[serde(default)]
    profiles: Vec<Profile>,
    #[serde(default)]
    active: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub mods: Vec<ModEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModEntry {
    /// Chemin du `.tpf`, absolu ou relatif au dossier du jeu.
    pub path: PathBuf,
    pub enabled: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { mods: Vec::new(), profiles: Vec::new(), active: 0 }.normalized()
    }
}

impl Config {
    pub fn load(game_dir: &Path) -> std::io::Result<Config> {
        let text = std::fs::read_to_string(game_dir.join(CONFIG_FILE_NAME))?;
        let config: Config = serde_json::from_str(&text).map_err(std::io::Error::other)?;
        Ok(config.normalized())
    }

    pub fn save(&self, game_dir: &Path) -> std::io::Result<()> {
        let mut config = self.clone();
        config.mods = config.active_mods().to_vec();
        let text = serde_json::to_string_pretty(&config).map_err(std::io::Error::other)?;
        std::fs::write(game_dir.join(CONFIG_FILE_NAME), text)
    }

    /// Garantit au moins un profil et un index actif valide. Un fichier de
    /// l'ancien format (seulement `mods`) devient le profil par défaut.
    fn normalized(mut self) -> Self {
        if self.profiles.is_empty() {
            self.profiles.push(Profile {
                name: DEFAULT_PROFILE_NAME.into(),
                mods: std::mem::take(&mut self.mods),
            });
        }
        // Les premières versions nommaient le profil automatique en français ; l'interface
        // traduit maintenant `DEFAULT_PROFILE_NAME` à l'affichage.
        if !self.profiles.iter().any(|p| p.name == DEFAULT_PROFILE_NAME) {
            if let Some(legacy) = self.profiles.iter_mut().find(|p| p.name == "Par défaut") {
                legacy.name = DEFAULT_PROFILE_NAME.into();
            }
        }
        self.active = self.active.min(self.profiles.len() - 1);
        self.mods = self.profiles[self.active].mods.clone();
        self
    }

    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active_mods(&self) -> &[ModEntry] {
        &self.profiles[self.active].mods
    }

    pub fn active_mods_mut(&mut self) -> &mut Vec<ModEntry> {
        &mut self.profiles[self.active].mods
    }

    /// Tous les mods référencés par au moins un profil.
    pub fn all_mods(&self) -> impl Iterator<Item = &ModEntry> {
        self.profiles.iter().flat_map(|p| &p.mods)
    }

    pub fn select_profile(&mut self, index: usize) -> Result<(), ProfileError> {
        if index >= self.profiles.len() {
            return Err(ProfileError::NotFound);
        }
        self.active = index;
        Ok(())
    }

    /// Crée un profil (vide, ou copie du profil actif) et l'active.
    pub fn create_profile(&mut self, name: &str, copy_active: bool) -> Result<(), ProfileError> {
        let name = self.check_name(name, None)?;
        let mods = if copy_active { self.active_mods().to_vec() } else { Vec::new() };
        self.profiles.push(Profile { name, mods });
        self.active = self.profiles.len() - 1;
        Ok(())
    }

    pub fn rename_profile(&mut self, index: usize, name: &str) -> Result<(), ProfileError> {
        let name = self.check_name(name, Some(index))?;
        let profile = self.profiles.get_mut(index).ok_or(ProfileError::NotFound)?;
        profile.name = name;
        Ok(())
    }

    pub fn delete_profile(&mut self, index: usize) -> Result<(), ProfileError> {
        if index >= self.profiles.len() {
            return Err(ProfileError::NotFound);
        }
        if self.profiles.len() == 1 {
            return Err(ProfileError::LastProfile);
        }
        self.profiles.remove(index);
        if self.active > index || self.active == self.profiles.len() {
            self.active -= 1;
        }
        Ok(())
    }

    fn check_name(&self, name: &str, renaming: Option<usize>) -> Result<String, ProfileError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ProfileError::EmptyName);
        }
        if name.chars().count() > MAX_PROFILE_NAME_LEN {
            return Err(ProfileError::NameTooLong);
        }
        let taken = self
            .profiles
            .iter()
            .enumerate()
            .any(|(i, p)| Some(i) != renaming && p.name.to_lowercase() == name.to_lowercase());
        if taken {
            return Err(ProfileError::NameTaken(name.to_owned()));
        }
        Ok(name.to_owned())
    }
}

/// Textures de remplacement indexées par empreinte.
pub type TextureMap = HashMap<u32, Arc<[u8]>>;

pub struct LoadReport {
    pub textures: TextureMap,
    /// Une ligne par mod : chargé (nombre de textures) ou erreur.
    pub messages: Vec<String>,
}

/// Charge les mods activés du profil actif, dans l'ordre de la liste.
pub fn load_textures(config: &Config, game_dir: &Path) -> LoadReport {
    let mut textures = TextureMap::new();
    let mut messages = Vec::new();
    for entry in config.active_mods().iter().filter(|m| m.enabled) {
        let path = game_dir.join(&entry.path);
        match tpf::read_file(&path) {
            Ok(pack) => {
                messages.push(format!(
                    "{} : {} textures, {} ignorées",
                    path.display(),
                    pack.textures.len(),
                    pack.skipped.len()
                ));
                for t in pack.textures {
                    textures.insert(t.hash, t.data.into());
                }
            }
            Err(e) => messages.push(format!("{} : {e}", path.display())),
        }
    }
    LoadReport { textures, messages }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str) -> ModEntry {
        ModEntry { path: path.into(), enabled: true }
    }

    #[test]
    fn old_format_becomes_default_profile() {
        let config: Config =
            serde_json::from_str(r#"{ "mods": [{ "path": "a.tpf", "enabled": true }] }"#).unwrap();
        let config = config.normalized();
        assert_eq!(config.profiles().len(), 1);
        assert_eq!(config.profiles()[0].name, DEFAULT_PROFILE_NAME);
        assert_eq!(config.active_mods(), [entry("a.tpf")]);
    }

    #[test]
    fn legacy_default_name_is_migrated() {
        let json = r#"{ "profiles": [{ "name": "Par défaut", "mods": [] }, { "name": "Autre", "mods": [] }] }"#;
        let config = serde_json::from_str::<Config>(json).unwrap().normalized();
        assert_eq!(config.profiles()[0].name, DEFAULT_PROFILE_NAME);
        assert_eq!(config.profiles()[1].name, "Autre");

        // Un « Default » existe déjà : « Par défaut » est alors un nom choisi, on n'y touche pas.
        let json = r#"{ "profiles": [{ "name": "Par défaut", "mods": [] }, { "name": "Default", "mods": [] }] }"#;
        let config = serde_json::from_str::<Config>(json).unwrap().normalized();
        assert_eq!(config.profiles()[0].name, "Par défaut");
    }

    #[test]
    fn saved_mods_follow_active_profile() {
        let dir = std::env::temp_dir().join(format!("dsmod-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let mut config = Config::default();
        config.active_mods_mut().push(entry("a.tpf"));
        config.create_profile("Autre", false).unwrap();
        config.active_mods_mut().push(entry("b.tpf"));
        config.save(&dir).unwrap();

        // Ce que lit la DLL : uniquement le champ `mods`.
        let raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join(CONFIG_FILE_NAME)).unwrap()).unwrap();
        assert_eq!(raw["mods"][0]["path"], "b.tpf");

        let mut loaded = Config::load(&dir).unwrap();
        loaded.select_profile(0).unwrap();
        loaded.save(&dir).unwrap();
        assert_eq!(Config::load(&dir).unwrap().active_mods(), [entry("a.tpf")]);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn profile_management_rules() {
        let mut config = Config::default();
        config.active_mods_mut().push(entry("a.tpf"));
        config.create_profile("Copie", true).unwrap();
        assert_eq!(config.active_index(), 1);
        assert_eq!(config.active_mods(), [entry("a.tpf")]);

        assert!(config.create_profile("  copie ", false).is_err());
        assert!(config.create_profile("   ", false).is_err());
        config.rename_profile(1, "COPIE").unwrap(); // même profil, casse différente
        assert!(config.rename_profile(0, "copie").is_err());

        config.delete_profile(0).unwrap();
        assert_eq!(config.active_index(), 0);
        assert_eq!(config.profiles()[0].name, "COPIE");
        assert!(config.delete_profile(0).is_err());
    }
}
