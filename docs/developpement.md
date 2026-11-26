# Développement

## Prérequis

- Rust stable (édition 2024, Rust ≥ 1.88) : `brew install rustup && rustup default stable`, ou
  [rustup.rs](https://rustup.rs). Le Makefile trouve `cargo` même quand rustup (installé par Homebrew) n'est pas
  dans le PATH du shell.
- Linux : les en-têtes GTK 3 (`sudo apt install libgtk-3-dev`).
- Optionnel : `ffmpeg` (pour `ffprobe`), utilisé par les suggestions vidéo.

## Commandes

```bash
make check          # cargo fmt --check, clippy -D warnings, tests : avant chaque commit
make test
make fmt
make run DIR=…      # lance l'application, éventuellement sur un dossier
make app-macos      # dist/Strata.app
make clean          # supprime target/ et dist/
```

`make help` liste toutes les cibles.

## Tests

`make test` lance :

- les **tests du cœur** : analyse, statistiques, suggestions, garde-fous, erreurs, comparaison de versions… ;
- la **logique des vues** : filtres, tri, fil d'Ariane, sélection… ;
- des **scénarios de bout en bout** qui pilotent la vraie application sans écran avec
  [`egui_kittest`](https://crates.io/crates/egui_kittest), en retrouvant les éléments par leur libellé
  d'accessibilité : analyse d'un dossier, navigation, raccourcis, recherche, dialogue de corbeille annulé,
  dossier illisible, annonce d'une nouvelle version.

Ils tournent en moins d'une seconde, sans écran ni accélération graphique. Les tests qui ont besoin du réseau
sont ignorés par défaut : `cargo test -- --ignored`. Deux tests ignorés touchent à la machine et se lancent à la
main : `real_sessions` (compte les onglets lus dans les sessions des navigateurs) et `real_browsers` (liste les
onglets des navigateurs ouverts ; avec `STRATA_TABS_CLOSE=1`, les enregistre puis les ferme).

`Strata --crash-test` plante exprès, pour vérifier le rapport de plantage : il apparaît au lancement suivant.

## Règles Git du dépôt

- Messages en français, à l'impératif, sans préfixe, avec un corps qui explique le pourquoi en listes `- `.
- Toute suppression passe par `src/safety.rs`.
- Les idées non traitées tout de suite vont dans `TODO.md`.
