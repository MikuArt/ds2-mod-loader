#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod detect;
mod error;
mod game;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use dsmod_core::config::{Config, ModEntry};
use serde::{Deserialize, Serialize};
use tauri::{Manager, State};

use error::{AppError, AppResult};
use game::DllStatus;

/// Réglages propres au launcher (la liste des mods, elle, vit dans le dossier du jeu).
#[derive(Default, Serialize, Deserialize)]
struct Settings {
    game_dir: Option<PathBuf>,
}

struct AppState {
    settings_file: PathBuf,
    settings: Mutex<Settings>,
}

impl AppState {
    fn game_dir(&self) -> AppResult<PathBuf> {
        self.settings.lock().unwrap().game_dir.clone().ok_or(AppError::NoGameDir)
    }

    fn set_game_dir(&self, dir: PathBuf) -> AppResult<()> {
        let mut settings = self.settings.lock().unwrap();
        settings.game_dir = Some(dir);
        let text = serde_json::to_string_pretty(&*settings).map_err(|e| AppError::Io { detail: e.to_string() })?;
        if let Some(parent) = self.settings_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.settings_file, text)?;
        Ok(())
    }
}

#[derive(Serialize, Default)]
struct View {
    game_dir: Option<String>,
    dll: Option<DllStatus>,
    /// Une autre d3d9.dll (ReShade…) est chargée après les mods.
    chained: bool,
    profiles: Vec<String>,
    active_profile: usize,
    /// Mods du profil actif.
    mods: Vec<ModView>,
    /// Problèmes non bloquants de la dernière action (fichiers refusés…).
    warnings: Vec<AppError>,
}

#[derive(Serialize)]
struct ModView {
    path: String,
    name: String,
    enabled: bool,
    size: Option<u64>,
}

/// Charge `dsmod.json`. Un fichier absent donne une configuration vide, mais un
/// fichier illisible est une erreur : l'écraser ferait perdre les profils.
fn load_config(dir: &Path) -> AppResult<Config> {
    match Config::load(dir) {
        Ok(config) => Ok(config),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(AppError::ConfigUnreadable { detail: e.to_string() }),
    }
}

fn view(state: &AppState, warnings: Vec<AppError>) -> AppResult<View> {
    let game_dir = state.settings.lock().unwrap().game_dir.clone();
    let Some(dir) = game_dir else {
        return Ok(View { warnings, ..View::default() });
    };
    let config = load_config(&dir)?;
    let mods = config
        .active_mods()
        .iter()
        .map(|m| ModView {
            name: m.path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            size: std::fs::metadata(dir.join(&m.path)).ok().map(|md| md.len()),
            path: m.path.to_string_lossy().into_owned(),
            enabled: m.enabled,
        })
        .collect();
    Ok(View {
        dll: Some(game::dll_status(&dir)),
        chained: game::is_chained(&dir),
        game_dir: Some(dir.to_string_lossy().into_owned()),
        profiles: config.profiles().iter().map(|p| p.name.clone()).collect(),
        active_profile: config.active_index(),
        mods,
        warnings,
    })
}

/// Charge la configuration, applique `change`, l'enregistre et supprime les
/// copies de `.tpf` qui ne servent plus à aucun profil.
fn edit_config(
    state: &AppState,
    change: impl FnOnce(&Path, &mut Config) -> AppResult<Vec<AppError>>,
) -> AppResult<View> {
    let dir = state.game_dir()?;
    let before = load_config(&dir)?;
    let mut after = before.clone();
    let warnings = change(&dir, &mut after)?;
    after.save(&dir)?;
    game::delete_removed_copies(&dir, &before, &after);
    view(state, warnings)
}

#[tauri::command]
fn get_state(state: State<AppState>) -> AppResult<View> {
    view(&state, Vec::new())
}

#[tauri::command]
fn set_game_dir(state: State<AppState>, path: PathBuf) -> AppResult<View> {
    // On accepte aussi le chemin de l'exécutable lui-même.
    let dir = if path.is_file() { path.parent().map(Path::to_path_buf).unwrap_or(path) } else { path };
    if !game::is_game_dir(&dir) {
        return Err(AppError::NotGameDir { path: dir.to_string_lossy().into_owned() });
    }
    state.set_game_dir(dir)?;
    view(&state, Vec::new())
}

/// Cherche le jeu sur l'ordinateur. Ne remplace pas un dossier choisi entre-temps à la main.
#[tauri::command]
async fn find_game(state: State<'_, AppState>) -> AppResult<View> {
    let found = tauri::async_runtime::spawn_blocking(detect::find_game).await.ok().flatten();
    if let Some(dir) = found {
        if state.game_dir().is_err() {
            state.set_game_dir(dir)?;
        }
    }
    view(&state, Vec::new())
}

#[tauri::command]
fn add_mods(state: State<AppState>, paths: Vec<PathBuf>) -> AppResult<View> {
    edit_config(&state, |dir, config| Ok(game::add_mods(dir, config, &paths)))
}

/// Enregistre la liste du profil actif telle que l'interface l'affiche (ordre, activation, retraits).
#[tauri::command]
fn set_mods(state: State<AppState>, mods: Vec<ModEntry>) -> AppResult<View> {
    edit_config(&state, |_, config| {
        *config.active_mods_mut() = mods;
        Ok(Vec::new())
    })
}

#[tauri::command]
fn select_profile(state: State<AppState>, index: usize) -> AppResult<View> {
    edit_config(&state, |_, config| Ok(config.select_profile(index).map(|_| Vec::new())?))
}

#[tauri::command]
fn create_profile(state: State<AppState>, name: String, copy: bool) -> AppResult<View> {
    edit_config(&state, |_, config| Ok(config.create_profile(&name, copy).map(|_| Vec::new())?))
}

#[tauri::command]
fn rename_profile(state: State<AppState>, index: usize, name: String) -> AppResult<View> {
    edit_config(&state, |_, config| Ok(config.rename_profile(index, &name).map(|_| Vec::new())?))
}

#[tauri::command]
fn delete_profile(state: State<AppState>, index: usize) -> AppResult<View> {
    edit_config(&state, |_, config| Ok(config.delete_profile(index).map(|_| Vec::new())?))
}

/// Nombre de textures d'un mod (lecture complète du fichier, d'où le thread séparé).
#[tauri::command]
async fn inspect_mod(state: State<'_, AppState>, path: PathBuf) -> AppResult<usize> {
    let file = state.game_dir()?.join(path);
    tauri::async_runtime::spawn_blocking(move || {
        dsmod_core::tpf::read_file(&file)
            .map(|pack| pack.textures.len())
            .map_err(|e| AppError::TpfUnreadable { detail: e.to_string() })
    })
    .await
    .map_err(|e| AppError::Io { detail: e.to_string() })?
}

#[tauri::command]
fn set_dll_installed(state: State<AppState>, installed: bool) -> AppResult<View> {
    let dir = state.game_dir()?;
    if installed {
        game::install_dll(&dir)?;
    } else {
        game::uninstall_dll(&dir)?;
    }
    view(&state, Vec::new())
}

#[tauri::command]
fn launch_game(state: State<AppState>) -> AppResult<View> {
    game::launch(&state.game_dir()?)?;
    view(&state, Vec::new())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let settings_file = app.path().app_config_dir()?.join("settings.json");
            let mut settings: Settings = std::fs::read_to_string(&settings_file)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
            // Un dossier qui n'existe plus est oublié : l'interface relancera la recherche.
            if settings.game_dir.as_deref().is_some_and(|dir| !game::is_game_dir(dir)) {
                settings.game_dir = None;
            }
            app.manage(AppState { settings_file, settings: Mutex::new(settings) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            set_game_dir,
            find_game,
            add_mods,
            set_mods,
            inspect_mod,
            set_dll_installed,
            launch_game,
            select_profile,
            create_profile,
            rename_profile,
            delete_profile
        ])
        .run(tauri::generate_context!())
        .expect("launcher startup failed");
}
