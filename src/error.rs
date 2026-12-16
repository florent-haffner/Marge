//! Errors of the core library.
//!
//! Messages are shown as-is in the interface, hence in French; the original
//! cause stays available through [`std::error::Error::source`].

use std::path::{Path, PathBuf};

use crate::i18n::{tr, trf};

/// Everything that can go wrong in Marge's core.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A safety rule refused to touch this path.
    #[error("{}", trf("{} : chemin protégé, laissé intact", &[&.path.display()]))]
    Protected { path: PathBuf },

    /// A file changed after the scan: deleting it would act on a version the
    /// user never saw (a duplicate may no longer be one).
    #[error("{}", trf("{} : modifié depuis l'analyse, laissé en place (relancez l'analyse)", &[&.path.display()]))]
    ChangedSinceScan { path: PathBuf },

    /// The scan target exists but is not a folder.
    #[error("{}", trf("{} n'est pas un dossier", &[&.path.display()]))]
    NotADirectory { path: PathBuf },

    /// Reading, writing or deleting a file failed.
    #[error("{} : {source}", .path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// The system trash refused the file (often: no trash on network volumes).
    #[error("{}", trf("{} : mise à la corbeille impossible ({})", &[&.path.display(), .source]))]
    Trash {
        path: PathBuf,
        #[source]
        source: trash::Error,
    },

    /// An uninstaller could not be started.
    #[error("{}", trf("le désinstalleur « {} » n'a pas pu être lancé : {}", &[.program, .source]))]
    UninstallerNotStarted {
        program: String,
        #[source]
        source: std::io::Error,
    },

    /// An uninstaller ran but reported a failure (or was cancelled).
    #[error("{}", trf("le désinstalleur « {} » a échoué ou a été annulé (code {})", &[.program, &format!("{:?}", .code)]))]
    UninstallerFailed { program: String, code: Option<i32> },

    /// The system scheduler (launchctl, systemctl, schtasks) refused.
    #[error("{}", trf("planification impossible avec « {} » : {}", &[.program, .detail]))]
    Scheduler { program: String, detail: String },

    /// A browser refused to list or close its tabs.
    #[error("{}", trf("navigateur : {}", &[.0]))]
    Browser(String),

    /// A browser is open while its data was to be cleared.
    #[error("{}", trf("{} est ouvert : fermez-le d'abord", &[.browser]))]
    BrowserOpen { browser: &'static str },

    /// A new version could not be downloaded, verified or put in place.
    #[error("{}", trf("mise à jour : {}", &[.0]))]
    Update(String),

    /// A video could not be re-encoded or put in place of its original.
    #[error("{}", trf("vidéo : {}", &[.0]))]
    Video(String),

    /// A local AI model could not be removed by its tool.
    #[error("{}", trf("modèle : {}", &[.0]))]
    Model(String),

    /// The user's home folder is unknown.
    #[error("{}", tr("dossier personnel introuvable"))]
    NoHome,

    /// A network request (the update check) failed.
    #[error("{}", trf("connexion impossible : {}", &[.0]))]
    Network(#[source] Box<dyn std::error::Error + Send + Sync>),

    /// A background thread or thread pool could not be created.
    #[error("{}", trf("tâche de fond impossible à lancer : {}", &[.0]))]
    Thread(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl Error {
    /// Wrap an I/O error with the path it concerns.
    pub fn io(path: &Path, source: std::io::Error) -> Self {
        Error::Io {
            path: path.to_path_buf(),
            source,
        }
    }

    /// The path concerned, when there is one.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Error::Protected { path }
            | Error::ChangedSinceScan { path }
            | Error::NotADirectory { path }
            | Error::Io { path, .. }
            | Error::Trash { path, .. } => Some(path),
            _ => None,
        }
    }
}

/// Result type of the core library.
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_name_the_path_and_keep_the_cause() {
        let e = Error::io(
            Path::new("/tmp/x"),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "refusé"),
        );
        assert_eq!(e.to_string(), "/tmp/x : refusé");
        assert!(std::error::Error::source(&e).is_some());
        assert_eq!(e.path(), Some(Path::new("/tmp/x")));

        let e = Error::Protected {
            path: "/System".into(),
        };
        assert!(e.to_string().contains("protégé"));
    }
}
