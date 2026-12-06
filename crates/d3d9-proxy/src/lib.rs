//! `d3d9.dll` de substitution, à placer dans le dossier de Dead Space 2.
//!
//! Le jeu charge cette DLL à la place de celle de Windows. Elle charge la vraie
//! `d3d9.dll` du système, lui transmet tous les appels et charge les mods listés
//! dans `dsmod.json`. Le remplacement des textures s'accroche ensuite au
//! périphérique Direct3D créé par le jeu.

mod hooks;
mod log;

use std::ffi::{c_void, CStr};
use std::path::PathBuf;
use std::sync::OnceLock;

use dsmod_core::config::{self, Config, TextureMap};
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GetProcAddress, LoadLibraryW,
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Dossier contenant cette DLL, c'est-à-dire le dossier du jeu.
fn own_dir() -> PathBuf {
    unsafe {
        let mut module: HMODULE = std::ptr::null_mut();
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            own_dir as *const u16,
            &mut module,
        );
        let mut buf = [0u16; 1024];
        let len = GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) as usize;
        let path = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
        path.parent().map(PathBuf::from).unwrap_or_default()
    }
}

/// La d3d9.dll à qui tout transmettre, chargée au premier besoin : l'autre d3d9.dll
/// mise de côté par le launcher (ReShade, ENB…) si elle existe, sinon celle du système
/// (SysWOW64 pour un jeu 32 bits).
fn real_d3d9() -> usize {
    static MODULE: OnceLock<usize> = OnceLock::new();
    *MODULE.get_or_init(|| unsafe {
        // La DLL du système d'abord : ReShade renommé ne fait que s'accrocher à celle-ci
        // quand il démarre, et plante si elle n'est pas encore chargée.
        let mut buf = [0u16; 512];
        let len = GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) as usize;
        let path = format!("{}\\d3d9.dll", String::from_utf16_lossy(&buf[..len]));
        let system = LoadLibraryW(wide(&path).as_ptr()) as usize;
        if system == 0 {
            log::write(&format!("ERREUR : impossible de charger {path}"));
        }
        chained_d3d9().unwrap_or(system)
    })
}

unsafe fn chained_d3d9() -> Option<usize> {
    let path = own_dir().join(config::CHAIN_DLL_NAME);
    let bytes = std::fs::read(&path).ok()?;
    // Une copie de cette DLL se chargerait elle-même en boucle.
    if bytes.windows(config::CONFIG_FILE_NAME.len()).any(|w| w == config::CONFIG_FILE_NAME.as_bytes()) {
        log::write(&format!("{} ignorée : c'est une copie de la DLL des mods", path.display()));
        return None;
    }
    let module = LoadLibraryW(wide(&path.to_string_lossy()).as_ptr()) as usize;
    if module == 0 {
        log::write(&format!("ERREUR : impossible de charger {}, d3d9.dll de Windows utilisée", path.display()));
        return None;
    }
    log::write(&format!("Chaînage : {} chargée après les mods", path.display()));
    Some(module)
}

fn real_proc(name: &CStr) -> Option<unsafe extern "system" fn() -> isize> {
    let module = real_d3d9();
    if module == 0 {
        return None;
    }
    unsafe { GetProcAddress(module as HMODULE, name.as_ptr().cast()) }
}

/// Textures des mods actifs, chargées une seule fois au premier appel du jeu.
fn textures() -> &'static TextureMap {
    static TEXTURES: OnceLock<TextureMap> = OnceLock::new();
    TEXTURES.get_or_init(|| {
        let dir = own_dir();
        log::write(&format!("Dossier du jeu : {}", dir.display()));
        let config = match Config::load(&dir) {
            Ok(c) => c,
            Err(e) => {
                log::write(&format!("Pas de configuration utilisable ({e}) : aucun mod chargé"));
                Config::default()
            }
        };
        let report = config::load_textures(&config, &dir);
        for line in &report.messages {
            log::write(line);
        }
        log::write(&format!("{} textures de remplacement prêtes", report.textures.len()));
        report.textures
    })
}

// ---------------------------------------------------------------------------
// Fonctions exportées par d3d9.dll
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "system" fn Direct3DCreate9(sdk_version: u32) -> *mut c_void {
    type F = unsafe extern "system" fn(u32) -> *mut c_void;
    textures();
    let Some(f) = real_proc(c"Direct3DCreate9") else {
        return std::ptr::null_mut();
    };
    let d3d = std::mem::transmute::<_, F>(f)(sdk_version);
    if !d3d.is_null() {
        hooks::hook_d3d9(d3d);
    }
    d3d
}

#[no_mangle]
pub unsafe extern "system" fn Direct3DCreate9Ex(sdk_version: u32, out: *mut *mut c_void) -> i32 {
    type F = unsafe extern "system" fn(u32, *mut *mut c_void) -> i32;
    const E_FAIL: i32 = 0x8000_4005u32 as i32;
    textures();
    let Some(f) = real_proc(c"Direct3DCreate9Ex") else {
        return E_FAIL;
    };
    let hr = std::mem::transmute::<_, F>(f)(sdk_version, out);
    if hr >= 0 && !out.is_null() && !(*out).is_null() {
        hooks::hook_d3d9(*out);
    }
    hr
}

/// Transmet un export à la vraie DLL, avec une valeur par défaut si elle est absente.
macro_rules! forward {
    ($name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty = $default:expr) => {
        #[no_mangle]
        pub unsafe extern "system" fn $name($($arg: $ty),*) -> $ret {
            type F = unsafe extern "system" fn($($ty),*) -> $ret;
            let name = CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes()).unwrap();
            match real_proc(name) {
                Some(f) => std::mem::transmute::<_, F>(f)($($arg),*),
                None => $default,
            }
        }
    };
}

forward!(D3DPERF_BeginEvent(color: u32, name: *const u16) -> i32 = -1);
forward!(D3DPERF_EndEvent() -> i32 = -1);
forward!(D3DPERF_SetMarker(color: u32, name: *const u16) -> () = ());
forward!(D3DPERF_SetRegion(color: u32, name: *const u16) -> () = ());
forward!(D3DPERF_QueryRepeatFrame() -> i32 = 0);
forward!(D3DPERF_SetOptions(options: u32) -> () = ());
forward!(D3DPERF_GetStatus() -> u32 = 0);
