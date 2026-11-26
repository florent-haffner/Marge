# Strata

**Où passe ton espace disque ?** Strata est un analyseur de stockage rapide pour macOS, Linux et Windows, écrit en
Rust. Il dresse la carte d'un dossier, d'un disque ou d'un partage réseau monté, en tire des statistiques
lisibles et propose des optimisations concrètes : vidéos à recompresser avec ffmpeg, doublons, gros fichiers
oubliés, caches régénérables…

![Vue d'ensemble, thème sombre](docs/screenshots/overview-dark.png)

| Explorateur (treemap)                                 | Suggestions                                                 |
|-------------------------------------------------------|-------------------------------------------------------------|
| ![Explorateur](docs/screenshots/explorer-light.png)   | ![Suggestions](docs/screenshots/suggestions-dark.png)       |
| **Fichiers**                                          | **Nettoyage**                                               |
| ![Fichiers](docs/screenshots/files-dark.png)          | ![Nettoyage](docs/screenshots/cleanup-light.png)            |

## Fonctionnalités

- **Analyse parallèle** (rayon) d'un dossier local ou réseau (SMB, NFS, AFP, SSHFS… repérés automatiquement),
  sans suivre les liens symboliques ; progression en direct et annulation.
- **Espace disque** du volume, sur l'accueil et en tête de la vue d'ensemble : utilisé, libre, total, et la
  part du dossier analysé.
- **Vue d'ensemble** de l'emplacement ciblé : taille, nombre de fichiers, âge médian pondéré par la taille,
  part de données dormantes, répartition par type (anneau), âge des données, distribution des tailles,
  extensions et dossiers les plus lourds. Tout se recalcule quand on descend dans l'arborescence.
- **Explorateur** : arbre dépliable avec la part de chaque élément, et treemap « squarified » sur deux niveaux
  (clic pour zoomer, clic droit pour révéler dans le Finder / l'Explorateur).
- **Fichiers** : tableau virtualisé, triable (taille, nom, dates) et filtrable (nom, catégorie, taille minimale,
  inactivité).
- **Suggestions** :
  - vidéos à recompresser en H.265/HEVC (analyse du codec et du débit par pixel avec `ffprobe` quand il est
    installé, sinon estimation d'après l'extension) → script `ffmpeg` qui écrit un `.hevc.mp4` à côté de
    l'original ;
  - doublons (même taille + empreinte du début, du milieu et de la fin) ;
  - gros fichiers oubliés (> 100 Mo, ni modifiés ni ouverts depuis 2 ans) ;
  - valeurs aberrantes (> 3 écarts-types en taille logarithmique dans leur catégorie, inutilisées depuis 6 mois) ;
  - caches et artefacts régénérables (`node_modules`, `target/`, `.venv`, `__pycache__`, DerivedData…) ;
  - installeurs et images disque déjà utilisés ; WAV/AIFF/BMP/TIFF à convertir sans perte ; gros journaux et CSV
    à compresser ; fichiers temporaires et téléchargements interrompus.
- **Nettoyage** : taille de la corbeille, des caches des navigateurs (Chrome, Safari, Firefox, Edge, Brave, Arc)
  et des outils de développement (Homebrew, pip/uv, npm, Cargo, Xcode), vidage en un clic avec confirmation.
- **Applications** : liste des applications installées (Mac, Windows, Linux) avec leur taille, et
  désinstallation propre avec leurs données :
  - **macOS** : l'application va à la corbeille, puis ses données dans `~/Library` (Application Support, Caches,
    Preferences, Containers, Saved Application State, HTTPStorages, WebKit, LaunchAgents), retrouvées par son
    identifiant exact ou ses noms ; les applications d'Apple ne sont jamais proposées ;
  - **Windows** : le désinstalleur officiel enregistré par l'application est lancé, puis ses dossiers dans
    `%APPDATA%` et `%LOCALAPPDATA%` vont à la corbeille ;
  - **Linux** : `flatpak uninstall`, `snap remove` ou le gestionnaire de paquets (`apt`, `dnf`, `pacman`, `zypper`)
    via `pkexec`, AppImage à la corbeille, puis `~/.config`, `~/.local/share`, `~/.cache`, `~/.var/app` ou `~/snap` ;
  - chaque dossier de données est listé et peut être décoché ; si le désinstalleur échoue, rien d'autre n'est
    supprimé.
- **Interface** : police du système, icônes vectorielles, thème clair / sombre qui suit le système (ou forcé
  depuis la barre latérale), barre latérale repliable, barre de titre intégrée sur macOS. Au lancement, Strata
  analyse le dossier personnel ; le sélecteur en haut de la fenêtre change de dossier à tout moment.
- **Raccourcis** : ⌘1 à ⌘6 pour les vues, ⌘O choisir un dossier, ⌘R réanalyser, ⌘F filtrer les fichiers,
  ⌘B barre latérale, ⌫ ou ⌘↑ dossier parent, Échap désélectionner (Ctrl à la place de ⌘ sous Linux et Windows).

## Garde-fous

Strata ne fait jamais de bêtise sur le système :

- **aucun fichier système** n'est touché, sur aucune plateforme : `/System`, `/Library`, `/Applications`,
  `/usr`, `/etc`, `/var`, `/opt`, `/private`… sous macOS et Linux ; `C:\Windows`, `Program Files`, `ProgramData`…
  sous Windows. Ni les racines de disque, ni les points de montage, ni le dossier personnel lui-même ;
- **aucune donnée d'application** : dans `~/Library` (macOS), `AppData` (Windows) ou `~/.config` (Linux), seuls
  les caches listés peuvent être vidés ; `.ssh`, `.gnupg`, `.aws`, `.kube`… et les applications installées
  (`.app`) sont exclus ;
- **aucun petit fichier** n'est proposé par les suggestions (moins de 1 Mo : marqueurs, verrous, caches que
  le système ou une application s'attend à trouver), ni rien dans un dossier caché (`~/.ollama`, `.git`…), sauf les
  caches de build régénérables comme `.venv` ;
- ces règles (`src/safety.rs`) s'appliquent à **chaque** action : elles filtrent les suggestions, et un clic sur
  « Corbeille » dans l'arbre ou le tableau est refusé pour un chemin protégé ;
- la suppression passe **par la corbeille du système**, après une confirmation qui liste les éléments ; seul le
  vidage des caches et de la corbeille est définitif, et il le dit avant de le faire ;
- la désinstallation n'accepte que l'application elle-même (dans un dossier Applications) et des dossiers placés
  directement dans un dossier de données connu de l'utilisateur, jamais ce dossier lui-même ni les données d'Apple ;
- les conversions ne suppriment rien : elles écrivent un nouveau fichier (`ffmpeg -n` n'écrase jamais) ;
- les cookies, mots de passe et historiques des navigateurs ne sont jamais touchés.

## Téléchargement

**macOS** (Apple Silicon et Intel, macOS 11+) : télécharge `Strata-<version>-macos-universal.dmg` depuis les
[releases](https://github.com/florent-haffner/Strata/releases), ouvre-le et glisse Strata dans Applications.
L'application n'est pas encore signée par un compte développeur Apple : au premier lancement, clic droit ›
**Ouvrir**, ou `xattr -dr com.apple.quarantine /Applications/Strata.app`.

Linux et Windows : à compiler depuis les sources pour l'instant (voir ci-dessous).

## Compiler depuis les sources

Il faut la chaîne Rust (édition 2024, Rust ≥ 1.88) :

```bash
brew install rustup && rustup default stable   # macOS ; ailleurs : https://rustup.rs
```

Optionnel, pour l'analyse fine des vidéos : `ffmpeg` (qui fournit `ffprobe`).

```bash
brew install ffmpeg        # macOS
sudo apt install ffmpeg    # Debian / Ubuntu
winget install ffmpeg      # Windows
```

Sous Linux, la compilation demande aussi les en-têtes GTK pour la boîte de dialogue de dossier
(`sudo apt install libgtk-3-dev`).

## Utilisation

```bash
make run                     # lance l'application
make run DIR=/Volumes/NAS    # analyse directement un dossier
make release                 # binaire optimisé dans target/release/Strata
make app-macos               # paquet dist/Strata.app
make dmg UNIVERSAL=1         # image disque macOS universelle (Apple Silicon + Intel)
make dist                    # archive du binaire pour la plateforme courante
```

Le Makefile trouve `cargo` même quand rustup (installé par Homebrew) n'est pas dans le PATH du shell.

En ligne de commande :

```text
Strata [DOSSIER] [--view overview|explorer|files|suggestions|cleanup|apps] [--app NOM] [--theme system|light|dark]
```

`--screenshot FICHIER.png` enregistre la fenêtre une fois l'analyse terminée puis quitte (sert aux captures
de ce README).

## Développement

```bash
make check   # cargo fmt --check, clippy -D warnings, tests
make test
make fmt
```

Tests : `make test` lance les tests du cœur (analyse, suggestions, garde-fous, erreurs…) et ceux de l'interface :
la logique des vues (filtres, tri, fil d'Ariane, sélection…) et des scénarios de bout en bout qui pilotent la vraie
application sans écran avec [`egui_kittest`](https://crates.io/crates/egui_kittest) (analyse d'un dossier, navigation,
raccourcis, recherche, dialogue de corbeille annulé, dossier illisible).

Les vues sont découpées en fonctions courtes qui renvoient ce que l'utilisateur a demandé (une navigation, une
action) au lieu de modifier l'état au milieu du dessin ; les erreurs du cœur sont typées (`strata::Error`).

Règles de code vérifiées par `make check` (voir `[lints]` dans `Cargo.toml`) : pas de code `unsafe`, idiomes
Rust 2018, pas d'`unwrap` hors des tests, ni `dbg!` ni `todo!`, et aucun avertissement de clippy.

Le dépôt contient une bibliothèque (`strata`, le cœur, sans interface) et l'exécutable `Strata` (l'interface egui).

| Module                    | Rôle                                                                  |
|---------------------------|-----------------------------------------------------------------------|
| `src/scan.rs`             | parcours parallèle, progression, arbre aplati en arène                |
| `src/model.rs`            | arène de nœuds (`Tree`, `Node`), catégories de fichiers               |
| `src/stats.rs`            | statistiques d'un sous-arbre (répartitions, âge médian…)              |
| `src/suggest/`            | suggestions : filtre commun, vidéo (`ffprobe`), doublons, heuristiques |
| `src/cleanup.rs`          | corbeille et caches connus (navigateurs, outils de développement)     |
| `src/apps/`               | applications installées : un module par plateforme, désinstallation   |
| `src/safety.rs`           | chemins protégés, vérifiés avant toute suppression                    |
| `src/fs.rs`               | espace occupé (fichiers creux, liens physiques), révéler, ouvrir, seule fonction de mise à la corbeille |
| `src/places.rs`           | emplacements rapides, volumes et montages réseau                      |
| `src/volume.rs`           | capacité d'un volume : total, utilisé, libre                          |
| `src/util.rs`             | formatage des tailles, nombres, âges et dates                         |
| `src/ui/app/`             | état de l'application et fenêtre : tâches de fond, barre latérale, barre du haut, écrans, dialogues, raccourcis |
| `src/ui/views/`           | une vue par fichier : vue d'ensemble, explorateur, fichiers, suggestions, nettoyage, applications |
| `src/ui/widgets/`         | widgets par famille : mise en page, boutons, graphiques, treemap, dialogues |
| `src/ui/fonts.rs`, `icons.rs`, `theme.rs`, `png.rs` | police système, icônes, palettes, écriture PNG |

Les tailles affichées sont l'espace réellement occupé sur le disque : un fichier creux (le disque virtuel
`Docker.raw`, qui annonce 1,8 To pour quelques dizaines de Go écrits) compte ses blocs alloués, et un fichier
à plusieurs liens physiques n'est compté qu'une fois. Sous Windows, c'est encore la taille apparente. Les clones
APFS (copies qui partagent leurs blocs) restent comptés à chaque copie. L'espace libre est celui que le système
annonce : sur macOS, il n'inclut pas l'espace « purgeable » que le Finder ajoute. Sur les volumes montés en `noatime` et sur beaucoup de partages réseau,
la date de dernière ouverture n'est pas fiable : les suggestions retiennent toujours la plus récente des deux
dates.

## Publier une version

1. Monter `version` dans `Cargo.toml` et committer.
2. Créer et pousser le tag correspondant : `git tag v0.2.0 && git push origin v0.2.0`.
3. Le workflow [`release-macos.yml`](.github/workflows/release-macos.yml) vérifie que le tag correspond à la
   version, lance `make check`, construit le `.dmg` universel et le dépose dans la release GitHub du tag, avec
   son empreinte SHA-256. On peut aussi le relancer à la main sur un tag existant (« Run workflow »).

La suite est dans [TODO.md](TODO.md).

## Licence

Strata est distribué au choix sous l'une des deux licences suivantes :

- licence Apache, version 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) ;
- licence MIT ([LICENSE-MIT](LICENSE-MIT)).

Sauf mention contraire, toute contribution proposée pour être intégrée à Strata est soumise à cette même double
licence, sans condition supplémentaire.
