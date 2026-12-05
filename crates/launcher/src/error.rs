//! Erreurs envoyées à l'interface sous forme de codes : c'est elle qui les traduit.
//! Les champs `detail` portent le message technique d'origine (système, fichier).

use dsmod_core::config::ProfileError;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum AppError {
    NoGameDir,
    NotGameDir { path: String },
    ConfigUnreadable { detail: String },
    Io { detail: String },
    ForeignDll,
    NotOurDll,
    DllInstall { detail: String },
    DllRemove { detail: String },
    Launch { detail: String },
    CopyFailed { file: String, detail: String },
    TpfUnreadable { detail: String },
    ProfileNotFound,
    LastProfile,
    EmptyName,
    NameTooLong,
    NameTaken { name: String },
}

impl From<ProfileError> for AppError {
    fn from(e: ProfileError) -> Self {
        match e {
            ProfileError::NotFound => AppError::ProfileNotFound,
            ProfileError::LastProfile => AppError::LastProfile,
            ProfileError::EmptyName => AppError::EmptyName,
            ProfileError::NameTooLong => AppError::NameTooLong,
            ProfileError::NameTaken(name) => AppError::NameTaken { name },
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::Io { detail: e.to_string() }
    }
}

pub type AppResult<T> = Result<T, AppError>;
