# Relief

**Où passe ton espace disque ?** Relief est un analyseur de stockage rapide pour macOS, Linux et Windows, écrit en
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
  inactivité). Par prudence, il ne liste d'abord que les fichiers d'au moins 1 Go inutilisés depuis un an
  (« Tout afficher » pour le reste), et « Tout mettre à la corbeille » s'arrête à 100 fichiers à la fois.
- **Suggestions** :
  - vidéos à recompresser en H.265/HEVC (analyse du codec et du débit par pixel avec `ffprobe` quand il est
    installé, sinon estimation d'après l'extension) → script `ffmpeg` qui écrit un `.hevc.mp4` à côté de
    l'original, réglé selon la résolution pour rester lisible partout (télés, Plex, téléphones, VLC) : 4:2:0
    Main ou Main 10, HDR conservé, son et sous-titres gardés (voir [docs/mesures.md](docs/mesures.md)) ;
    « Optimiser automatiquement… » le fait lui-même pour toute une série, même sur un NAS : chaque vidéo
    vérifiée prend la place de son original sous le même nom (Plex la retrouve), l'original étant gardé
    30 jours dans un dossier que Plex ignore ;
  - doublons (même taille + empreinte du début, du milieu et de la fin) ;
  - gros fichiers oubliés (> 100 Mo, ni modifiés ni ouverts depuis 2 ans) ;
  - valeurs aberrantes (> 3 écarts-types en taille logarithmique dans leur catégorie, inutilisées depuis 6 mois) ;
  - caches et artefacts régénérables (`node_modules`, `target/`, `.venv`, `__pycache__`, DerivedData…) ;
  - installeurs et images disque déjà utilisés ; WAV/AIFF/BMP/TIFF à convertir sans perte ; gros journaux et CSV
    à compresser ; fichiers temporaires et téléchargements interrompus.
- **Nettoyage** : taille de la corbeille, des caches des navigateurs (Chrome, Safari, Firefox, Edge, Brave, Arc)
  et des outils de développement (Homebrew, pip/uv, npm, Cargo, Xcode), vidage en un clic avec confirmation.
- **Nettoyage intelligent** : dès le lancement, un bandeau en tête de l'accueil, de la vue d'ensemble et du
  Nettoyage annonce ce qui peut être libéré sans risque (corbeille, caches des navigateurs et du développement).
  Un clic ouvre la liste de ce qui sera vidé, tout coché ; rien ne part sans cette autorisation, et on peut y
  demander de le refaire chaque semaine.
- **Onglets des navigateurs** : « Ranger les onglets » enregistre la liste des onglets ouverts de Safari,
  Chrome, Firefox, Edge, Brave, Arc, Vivaldi, Opera ou Chromium dans un fichier de favoris réimportable
  (`~/Documents/Relief`), puis ferme leurs fenêtres après confirmation. Sur Mac, la liste vient du navigateur
  (AppleScript) ; sous Windows et Linux, et pour Firefox partout, du fichier de session qu'il tient à jour.
  La fermeture passe par le bouton de fermeture des fenêtres (`WM_CLOSE`, `wmctrl`), jamais par un arrêt forcé.
- **Nettoyage automatique** : un bouton, après avoir montré exactement ce qui sera vidé, demande au système
  (launchd, systemd, Planificateur de tâches) de vider chaque semaine les caches de développement, qui se
  reconstruisent seuls. Jamais la corbeille, les navigateurs ni les documents ; désactivable au même endroit.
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
  depuis la barre latérale), barre latérale repliable, barre de titre intégrée sur macOS. Au lancement, Relief
  analyse le dossier personnel ; le sélecteur en haut de la fenêtre change de dossier à tout moment.
- **Mises à jour** : au lancement, Relief demande à GitHub s'il existe une version plus récente et, le cas
  échéant, l'annonce discrètement en bas de la barre latérale et dans « À propos » (un clic ouvre la page de
  téléchargement). Une seule requête anonyme, sans aucune donnée sur la machine ni le disque ; hors ligne, rien
  ne s'affiche. Désactivable avec `--no-update-check` ou la variable d'environnement `RELIEF_NO_UPDATE_CHECK=1`.
- **Plantages** : un rapport reste sur la machine ; au lancement suivant, Relief le montre (dossier personnel et
  nom masqués) et propose de le signaler par un ticket GitHub prérempli, jamais envoyé sans toi. « Signaler un
  bug… » dans « À propos ».
- **Raccourcis** : ⌘1 à ⌘6 pour les vues, ⌘O choisir un dossier, ⌘R réanalyser, ⌘F filtrer les fichiers,
  ⌘B barre latérale, ⌫ ou ⌘↑ dossier parent, Échap désélectionner (Ctrl à la place de ⌘ sous Linux et Windows).

## Garde-fous

Relief ne fait jamais de bêtise sur le système :

- **aucun fichier système** ni **donnée d'application** n'est touché, sur aucune plateforme : seuls les caches
  listés peuvent être vidés, et les secrets (`.ssh`, `.gnupg`, `.aws`…) sont exclus ;
- les règles de `src/safety.rs` s'appliquent à **chaque** action, quel que soit le bouton cliqué ;
- la suppression passe **par la corbeille du système**, après une confirmation qui liste les éléments ; seul le
  vidage des caches et de la corbeille est définitif, et il le dit avant ;
- les conversions ne suppriment rien, et les cookies, mots de passe et historiques ne sont jamais touchés.

Le détail est dans [docs/garde-fous.md](docs/garde-fous.md). Relief n'envoie rien sur le réseau, à part une
requête anonyme pour vérifier les mises à jour : voir [docs/confidentialite.md](docs/confidentialite.md).

## Téléchargement

Dernière version : **[0.1.0](https://github.com/florent-haffner/Relief/releases/tag/v0.1.0)**
([toutes les versions](https://github.com/florent-haffner/Relief/releases)).

| Système                                 | Fichier                                                                                    |
| --------------------------------------- | ------------------------------------------------------------------------------------------ |
| macOS 11+ (Apple Silicon et Intel)      | [Relief-0.1.0-macos-universal.dmg](https://github.com/florent-haffner/Relief/releases/download/v0.1.0/Relief-0.1.0-macos-universal.dmg)                    |
| Windows (x86_64)                        | [Relief-0.1.0-windows-x86_64.zip](https://github.com/florent-haffner/Relief/releases/download/v0.1.0/Relief-0.1.0-windows-x86_64.zip)                      |
| Linux x86_64                            | [AppImage](https://github.com/florent-haffner/Relief/releases/download/v0.1.0/Relief-0.1.0-linux-x86_64.AppImage) · [.tar.gz](https://github.com/florent-haffner/Relief/releases/download/v0.1.0/Relief-0.1.0-x86_64-unknown-linux-gnu.tar.gz)   |
| Linux ARM64                             | [AppImage](https://github.com/florent-haffner/Relief/releases/download/v0.1.0/Relief-0.1.0-linux-aarch64.AppImage) · [.tar.gz](https://github.com/florent-haffner/Relief/releases/download/v0.1.0/Relief-0.1.0-aarch64-unknown-linux-gnu.tar.gz) |

**macOS** : ouvre le `.dmg` et glisse Relief dans Applications. L'application n'est pas encore notarisée par
Apple : au premier lancement, macOS affiche « Élément « Relief » non ouvert ». Clique sur **Terminé** (pas sur
« Placer dans la corbeille »), puis au choix :

- **Réglages Système › Confidentialité et sécurité**, section Sécurité : **Ouvrir quand même**, puis confirme
  (le bouton reste affiché environ une heure après la tentative d'ouverture) ;
- ou, dans un terminal : `xattr -dr com.apple.quarantine /Applications/Relief.app`.

Sur macOS 14 et avant, un clic droit sur Relief › **Ouvrir** suffit aussi.

**Linux** : rends l'AppImage exécutable (`chmod +x Relief-*.AppImage`) puis lance-la ; l'archive `.tar.gz`
contient le binaire seul. Il faut GTK 3 sur le système (présent sur les bureaux GNOME, KDE, Xfce…).

**Windows** : décompresse le `.zip` et lance `Relief.exe`. Le binaire n'est pas encore signé : SmartScreen
avertit au premier lancement (› **Informations complémentaires** › **Exécuter quand même**).

Chaque fichier est accompagné de son empreinte SHA-256 (`.sha256`, sur la page de la version).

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
make release                 # binaire optimisé dans target/release/Relief
make app-macos               # paquet dist/Relief.app
make dmg UNIVERSAL=1         # image disque macOS universelle (Apple Silicon + Intel)
make dist                    # archive du binaire pour la plateforme courante
make appimage                # Linux : AppImage (appimagetool requis)
make icons                   # régénère les icônes Windows et Linux depuis l'icône dessinée
```

Le Makefile trouve `cargo` même quand rustup (installé par Homebrew) n'est pas dans le PATH du shell.

En ligne de commande :

```text
Relief [DOSSIER] [--view overview|explorer|files|suggestions|cleanup|apps] [--app NOM] [--theme system|light|dark] [--no-update-check]
```

`--screenshot FICHIER.png` enregistre la fenêtre une fois l'analyse terminée puis quitte (sert aux captures
de ce README).

## Documentation

Le dossier [`docs/`](docs/README.md) détaille :

- [comment les tailles sont mesurées et d'où viennent les suggestions](docs/mesures.md) ;
- [les garde-fous](docs/garde-fous.md) et [la confidentialité](docs/confidentialite.md) ;
- [l'architecture du code](docs/architecture.md), [le développement](docs/developpement.md) (`make check`,
  tests, règles Git) et [la distribution](docs/distribution.md) (publier une version, signature macOS).

La suite est dans [TODO.md](TODO.md).

## Licence

Relief est distribué au choix sous l'une des deux licences suivantes :

- licence Apache, version 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) ;
- licence MIT ([LICENSE-MIT](LICENSE-MIT)).

Sauf mention contraire, toute contribution proposée pour être intégrée à Relief est soumise à cette même double
licence, sans condition supplémentaire.
