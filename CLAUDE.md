# Relief

Analyseur d'espace disque multiplateforme (macOS, Linux, Windows) en Rust + egui. Voir `README.md` pour l'usage et
`TODO.md` pour la suite.

## Git

- Règles communes (identité, commits, push, fusions, aucune mention de Claude) : `~/.claude/CLAUDE.md` ; le hook
  partagé les fait respecter, `--no-verify` interdit.
- Branche principale : `master` ; remote `origin` = `git@github.com:florent-haffner/Relief.git` (SSH).
- Messages de commit en français, à l'impératif, sans préfixe, avec un corps qui explique le pourquoi en listes `- `.

## Code

- `make check` (fmt, clippy `-D warnings`, tests) avant chaque commit.
- `target/` ne reste pas sur le disque : les tâches `make` le suppriment après une compilation réussie
  (`KEEP_TARGET=1` pour en enchaîner). Après un `cargo` direct, finir par `make clean-target`.
- Toute suppression passe par `src/safety.rs` : jamais de fichier système ni de donnée d'application.
- Code, commentaires et documentation (README, docs/, notes de release) en anglais ; TODO et interface en français.
- Interface : on vouvoie l'utilisateur (« vos documents », « Choisissez… »), jamais de tutoiement ; formes de
  politesse aussi dans les traductions (« Sie », « Lei »).
- Idées et demandes non traitées tout de suite : dans `TODO.md`.
