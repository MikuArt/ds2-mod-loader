//! Interception des interfaces COM de Direct3D 9 par remplacement d'entrées de vtable.
//!
//! Tous les objets d'une même classe partagent leur vtable : on la modifie une fois
//! et on garde l'adresse d'origine pour lui transmettre l'appel.
//!
//! Remplacement des textures : la première fois que le jeu attache une texture
//! (`SetTexture`), son contenu est déjà rempli. On calcule alors son empreinte comme
//! TexMod, et si un mod la fournit on attache notre texture à la place. Le résultat
//! est mis en cache par adresse de texture et oublié quand le jeu la libère (`Release`).

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READWRITE};

use crate::{log, textures, wide};

// Index dans les vtables (ordre de déclaration des interfaces dans d3d9.h).
const D3D9_CREATE_DEVICE: usize = 16;
const DEVICE_SET_TEXTURE: usize = 65;
const UNKNOWN_RELEASE: usize = 2;
const RESOURCE_GET_TYPE: usize = 10;
const TEXTURE_GET_LEVEL_DESC: usize = 17;
const TEXTURE_LOCK_RECT: usize = 19;
const TEXTURE_UNLOCK_RECT: usize = 20;

const D3DRTYPE_TEXTURE: u32 = 3;
const D3DLOCK_READONLY: u32 = 0x10;

static REAL_CREATE_DEVICE: AtomicUsize = AtomicUsize::new(0);
static REAL_SET_TEXTURE: AtomicUsize = AtomicUsize::new(0);
static REAL_TEXTURE_RELEASE: AtomicUsize = AtomicUsize::new(0);

/// Lit l'entrée `index` de la vtable de `object`.
unsafe fn vtable_entry(object: *mut c_void, index: usize) -> usize {
    *(*(object as *const *const usize)).add(index)
}

/// Remplace l'entrée `index` de la vtable de `object` par `hook`.
/// Retourne l'adresse d'origine, ou `None` si la vtable était déjà modifiée.
unsafe fn patch_vtable(object: *mut c_void, index: usize, hook: usize) -> Option<usize> {
    let vtable = *(object as *const *mut usize);
    let slot = vtable.add(index);
    let original = *slot;
    if original == hook {
        return None;
    }
    let mut old = 0;
    if VirtualProtect(slot.cast(), size_of::<usize>(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
        log::write("ERREUR : vtable non modifiable");
        return None;
    }
    *slot = hook;
    VirtualProtect(slot.cast(), size_of::<usize>(), old, &mut old);
    Some(original)
}

pub unsafe fn hook_d3d9(d3d: *mut c_void) {
    if let Some(original) = patch_vtable(d3d, D3D9_CREATE_DEVICE, create_device as *const () as usize) {
        REAL_CREATE_DEVICE.store(original, Ordering::SeqCst);
        log::write("IDirect3D9 intercepté");
    }
}

type CreateDeviceFn = unsafe extern "system" fn(
    *mut c_void,
    u32,
    u32,
    *mut c_void,
    u32,
    *mut c_void,
    *mut *mut c_void,
) -> i32;

unsafe extern "system" fn create_device(
    this: *mut c_void,
    adapter: u32,
    device_type: u32,
    focus_window: *mut c_void,
    behavior: u32,
    params: *mut c_void,
    device: *mut *mut c_void,
) -> i32 {
    let real: CreateDeviceFn = std::mem::transmute(REAL_CREATE_DEVICE.load(Ordering::SeqCst));
    let hr = real(this, adapter, device_type, focus_window, behavior, params, device);
    log::write(&format!("CreateDevice : hr=0x{:08X}", hr as u32));
    if hr >= 0 && !device.is_null() && !(*device).is_null() && !textures().is_empty() {
        if let Some(original) =
            patch_vtable(*device, DEVICE_SET_TEXTURE, set_texture as *const () as usize)
        {
            REAL_SET_TEXTURE.store(original, Ordering::SeqCst);
            log::write("SetTexture intercepté");
        }
    }
    hr
}

// ---------------------------------------------------------------------------
// Cache : texture du jeu -> texture de remplacement (0 = aucune)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct State {
    replacements: HashMap<usize, usize>,
    seen: u32,
    unreadable: u32,
    replaced: u32,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(State::default))
}

type SetTextureFn = unsafe extern "system" fn(*mut c_void, u32, *mut c_void) -> i32;
type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

unsafe extern "system" fn set_texture(device: *mut c_void, stage: u32, texture: *mut c_void) -> i32 {
    let real: SetTextureFn = std::mem::transmute(REAL_SET_TEXTURE.load(Ordering::SeqCst));
    if texture.is_null() {
        return real(device, stage, texture);
    }

    let key = texture as usize;
    let cached = with_state(|s| s.replacements.get(&key).copied());
    let replacement = match cached {
        Some(r) => r,
        None => {
            if !track_release(texture) {
                return real(device, stage, texture);
            }
            // Pas de verrou pendant l'analyse : D3DX peut rappeler Release.
            let r = analyze(device, texture);
            with_state(|s| {
                s.replacements.insert(key, r);
                s.seen += 1;
                if s.seen % 500 == 0 {
                    log::write(&format!(
                        "{} textures vues, {} illisibles, {} remplacées",
                        s.seen, s.unreadable, s.replaced
                    ));
                }
            });
            r
        }
    };

    let bound = if replacement != 0 { replacement as *mut c_void } else { texture };
    real(device, stage, bound)
}

/// Accroche `Release` sur la classe de cette texture pour savoir quand l'oublier.
/// Retourne `false` si la texture vient d'une classe qu'on ne sait pas suivre.
unsafe fn track_release(texture: *mut c_void) -> bool {
    let hook = texture_release as *const () as usize;
    let current = vtable_entry(texture, UNKNOWN_RELEASE);
    if current == hook {
        return true;
    }
    let known = REAL_TEXTURE_RELEASE.load(Ordering::SeqCst);
    if known != 0 && known != current {
        return false;
    }
    if let Some(original) = patch_vtable(texture, UNKNOWN_RELEASE, hook) {
        REAL_TEXTURE_RELEASE.store(original, Ordering::SeqCst);
    }
    true
}

unsafe extern "system" fn texture_release(this: *mut c_void) -> u32 {
    let real: ReleaseFn = std::mem::transmute(REAL_TEXTURE_RELEASE.load(Ordering::SeqCst));
    let remaining = real(this);
    if remaining == 0 {
        let removed = with_state(|s| s.replacements.remove(&(this as usize)));
        if let Some(replacement) = removed.filter(|&r| r != 0) {
            real(replacement as *mut c_void);
        }
    }
    remaining
}

// ---------------------------------------------------------------------------
// Empreinte et création du remplacement
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Default)]
struct SurfaceDesc {
    format: u32,
    kind: u32,
    usage: u32,
    pool: u32,
    multi_sample_type: u32,
    multi_sample_quality: u32,
    width: u32,
    height: u32,
}

#[repr(C)]
struct LockedRect {
    pitch: i32,
    bits: *const u8,
}

/// Retourne la texture de remplacement (0 si aucune).
unsafe fn analyze(device: *mut c_void, texture: *mut c_void) -> usize {
    let get_type: unsafe extern "system" fn(*mut c_void) -> u32 =
        std::mem::transmute(vtable_entry(texture, RESOURCE_GET_TYPE));
    if get_type(texture) != D3DRTYPE_TEXTURE {
        return 0;
    }
    let Some(hash) = texture_hash(texture) else {
        with_state(|s| s.unreadable += 1);
        return 0;
    };

    let Some(data) = textures().get(&hash) else {
        return 0;
    };

    match create_texture_from_dds(device, data) {
        Some(replacement) => {
            with_state(|s| s.replaced += 1);
            log::write(&format!("Remplacée : 0x{hash:08X}"));
            replacement
        }
        None => {
            log::write(&format!("ERREUR : 0x{hash:08X} : DDS illisible par D3DX"));
            0
        }
    }
}

/// Empreinte TexMod du niveau 0 : CRC32 sans l'inversion finale, calculé d'un bloc sur
/// `largeur × hauteur × bits / 8` octets à partir du début de la zone verrouillée.
unsafe fn texture_hash(texture: *mut c_void) -> Option<u32> {
    let get_level_desc: unsafe extern "system" fn(*mut c_void, u32, *mut SurfaceDesc) -> i32 =
        std::mem::transmute(vtable_entry(texture, TEXTURE_GET_LEVEL_DESC));
    let lock_rect: unsafe extern "system" fn(*mut c_void, u32, *mut LockedRect, *const c_void, u32) -> i32 =
        std::mem::transmute(vtable_entry(texture, TEXTURE_LOCK_RECT));
    let unlock_rect: unsafe extern "system" fn(*mut c_void, u32) -> i32 =
        std::mem::transmute(vtable_entry(texture, TEXTURE_UNLOCK_RECT));

    let mut desc = SurfaceDesc::default();
    if get_level_desc(texture, 0, &mut desc) < 0 {
        return None;
    }
    let bits = bits_per_pixel(desc.format)?;
    let size = (bits as usize * desc.width as usize * desc.height as usize) / 8;

    let mut locked = LockedRect { pitch: 0, bits: std::ptr::null() };
    if lock_rect(texture, 0, &mut locked, std::ptr::null(), D3DLOCK_READONLY) < 0 {
        return None;
    }
    let hash = (!locked.bits.is_null())
        .then(|| !crc32fast::hash(std::slice::from_raw_parts(locked.bits, size)));
    unlock_rect(texture, 0);
    hash
}

fn bits_per_pixel(format: u32) -> Option<u32> {
    const fn fourcc(s: &[u8; 4]) -> u32 {
        u32::from_le_bytes(*s)
    }
    Some(match format {
        20 => 24,
        21 | 22 | 31..=35 | 62..=64 | 67 | 112 | 114 => 32,
        23..=26 | 29 | 30 | 40 | 51 | 60 | 61 | 81 | 111 => 16,
        27 | 28 | 41 | 50 | 52 => 8,
        36 | 110 | 113 | 115 => 64,
        116 => 128,
        f if f == fourcc(b"DXT1") => 4,
        f if f == fourcc(b"DXT2") || f == fourcc(b"DXT3") => 8,
        f if f == fourcc(b"DXT4") || f == fourcc(b"DXT5") => 8,
        _ => return None,
    })
}

type CreateFromMemoryFn =
    unsafe extern "system" fn(*mut c_void, *const c_void, u32, *mut *mut c_void) -> i32;

fn d3dx_create_from_memory() -> Option<CreateFromMemoryFn> {
    static FUNCTION: OnceLock<usize> = OnceLock::new();
    let f = *FUNCTION.get_or_init(|| unsafe {
        for version in (24..=43).rev() {
            let name = format!("d3dx9_{version}.dll");
            let module = LoadLibraryW(wide(&name).as_ptr());
            if module.is_null() {
                continue;
            }
            if let Some(f) = GetProcAddress(module, c"D3DXCreateTextureFromFileInMemory".as_ptr().cast()) {
                log::write(&format!("Chargement des DDS avec {name}"));
                return f as usize;
            }
        }
        log::write("ERREUR : aucune d3dx9_XX.dll trouvée, installer DirectX End-User Runtime");
        0
    });
    (f != 0).then(|| unsafe { std::mem::transmute::<usize, CreateFromMemoryFn>(f) })
}

unsafe fn create_texture_from_dds(device: *mut c_void, data: &[u8]) -> Option<usize> {
    let create = d3dx_create_from_memory()?;
    let mut texture: *mut c_void = std::ptr::null_mut();
    let hr = create(device, data.as_ptr().cast(), data.len() as u32, &mut texture);
    (hr >= 0 && !texture.is_null()).then_some(texture as usize)
}
