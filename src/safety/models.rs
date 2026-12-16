//! Local AI models: the one exception to the protection of hidden folders.
//!
//! The Hugging Face cache and LM Studio keep their models below hidden
//! folders of the home (`~/.cache/huggingface/hub`, `~/.lmstudio/models`),
//! which [`super::protected`] refuses as a whole. Only one model folder at a
//! time may go to the trash: a `models--<org>--<name>` folder directly in a
//! hub cache, or a `<publisher>/<repository>` folder directly in an LM Studio
//! model folder. Never the cache or the model folder itself, nothing else in
//! them, nothing outside the home, nothing reached through a link. Ollama and
//! Docker models are removed by their own command, never by Marge.

use std::path::{Component, Path, PathBuf};

use super::paths::HOME_SECRETS;
use crate::system::places::home;

/// May this model folder go to the trash?
pub fn model_dir_allowed(path: &Path) -> bool {
    // A link could point anywhere: only a real folder.
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        return false;
    }
    model_dir_allowed_in(
        path,
        home().as_deref(),
        &crate::models::hub_dirs(),
        &crate::models::lmstudio_dirs(),
    )
}

fn model_dir_allowed_in(
    path: &Path,
    home: Option<&Path>,
    hubs: &[PathBuf],
    lmstudio: &[PathBuf],
) -> bool {
    let Some(home) = home else { return false };
    if path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return false;
    }
    let Ok(rel) = path.strip_prefix(home) else {
        return false;
    };
    let first = rel
        .components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    if first.is_none_or(|f| HOME_SECRETS.contains(&f.as_str())) {
        return false;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let Some(parent) = path.parent() else {
        return false;
    };
    let hf = name.len() > "models--".len()
        && name.starts_with("models--")
        && hubs.iter().any(|h| h == parent);
    let lm = !name.starts_with('.')
        && parent
            .file_name()
            .is_some_and(|p| !p.to_string_lossy().starts_with('.'))
        && parent
            .parent()
            .is_some_and(|root| lmstudio.iter().any(|l| l == root));
    hf || lm
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn only_one_model_folder_of_a_known_store() {
        let home = Path::new("/Users/alice");
        let hub = PathBuf::from("/Users/alice/.cache/huggingface/hub");
        let lms = PathBuf::from("/Users/alice/.lmstudio/models");
        let ok = |s: &str| {
            model_dir_allowed_in(
                Path::new(s),
                Some(home),
                std::slice::from_ref(&hub),
                std::slice::from_ref(&lms),
            )
        };
        assert!(ok(
            "/Users/alice/.cache/huggingface/hub/models--Qwen--Qwen3-8B"
        ));
        assert!(ok(
            "/Users/alice/.lmstudio/models/lmstudio-community/Qwen3-8B-GGUF"
        ));
        // The stores themselves and what surrounds them stay.
        assert!(!ok("/Users/alice/.cache/huggingface/hub"));
        assert!(!ok("/Users/alice/.cache/huggingface/hub/models--"));
        assert!(!ok("/Users/alice/.cache/huggingface/hub/datasets--x--y"));
        assert!(!ok("/Users/alice/.cache/huggingface/token"));
        assert!(!ok(
            "/Users/alice/.cache/huggingface/hub/models--Qwen--Qwen3-8B/blobs"
        ));
        assert!(!ok("/Users/alice/.lmstudio/models"));
        assert!(!ok("/Users/alice/.lmstudio/models/lmstudio-community"));
        assert!(!ok("/Users/alice/.lmstudio/models/a/b/c"));
        assert!(!ok("/Users/alice/.lmstudio/models/.internal/x"));
        assert!(!ok("/Users/alice/.lmstudio/settings.json"));
        assert!(!ok("/Users/alice/.ollama/models"));
        assert!(!ok("/Users/alice/.cache/huggingface/hub/../../../.ssh"));
        // A store set outside the home (HF_HOME=/opt/hf) is not followed.
        let outside = [PathBuf::from("/opt/hf/hub")];
        assert!(!model_dir_allowed_in(
            Path::new("/opt/hf/hub/models--a--b"),
            Some(home),
            &outside,
            &[]
        ));
        assert!(!model_dir_allowed_in(
            Path::new("/Users/alice/.cache/huggingface/hub/models--a--b"),
            None,
            std::slice::from_ref(&hub),
            &[]
        ));
    }

    #[test]
    fn links_are_refused() {
        let dir = crate::system::fs::test_dir();
        let real = dir.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let link = dir.path().join("models--a--b");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(!model_dir_allowed(&link));
        assert!(!model_dir_allowed(&dir.path().join("missing")));
    }
}
