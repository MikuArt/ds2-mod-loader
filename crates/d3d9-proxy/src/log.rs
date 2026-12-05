//! Journal `dsmod.log` dans le dossier du jeu, recréé à chaque lancement.

use std::fs::File;
use std::io::Write;
use std::sync::Mutex;

static LOG: Mutex<Option<File>> = Mutex::new(None);

pub fn write(line: &str) {
    let Ok(mut log) = LOG.lock() else { return };
    if log.is_none() {
        *log = File::create(super::own_dir().join("dsmod.log")).ok();
    }
    if let Some(file) = log.as_mut() {
        let _ = writeln!(file, "{line}");
        let _ = file.flush();
    }
}
