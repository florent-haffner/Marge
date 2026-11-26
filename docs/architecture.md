# Architecture

Le dépôt contient deux cibles :

- la bibliothèque **`relief`** (`src/lib.rs`) : tout le cœur, sans interface ni dépendance graphique ;
- l'exécutable **`Relief`** (`src/main.rs`, `src/ui/`) : l'interface egui, qui appelle la bibliothèque.

Cette séparation permet de tester le cœur seul et d'ajouter d'autres façades (ligne de commande JSON, serveur
MCP : voir le TODO) sans toucher à l'interface.

## Flux de données

```text
dossier ──scan (rayon, parallèle)──▶ Tree (arène de nœuds)
                                     ├─▶ stats    : répartitions, âges, tailles du sous-arbre affiché
                                     └─▶ suggest  : vidéos, doublons, heuristiques ──▶ filtre safety
cleanup / apps ──▶ cibles à vider ou désinstaller ──▶ fs::trash_all ──▶ safety::protected
```

- `scan` parcourt le dossier en parallèle et construit un `Tree` aplati : un `Vec<Node>` où chaque nœud
  désigne son parent et ses enfants par indice (`NodeId`). C'est compact et rapide à parcourir.
- Les statistiques sont recalculées à chaque changement de dossier affiché ; les suggestions sont calculées une
  fois par analyse, en tâche de fond, et annulables.

## Modules du cœur

| Module            | Rôle                                                                              |
|-------------------|-----------------------------------------------------------------------------------|
| `scan.rs`         | parcours parallèle, progression, annulation                                       |
| `model.rs`        | arène de nœuds (`Tree`, `Node`), catégories de fichiers                           |
| `stats.rs`        | statistiques d'un sous-arbre (répartitions, âge médian pondéré…)                  |
| `suggest/`        | suggestions : filtre commun, vidéo (`ffprobe`), doublons, heuristiques            |
| `cleanup.rs`      | corbeille et caches connus (navigateurs, outils de développement)                 |
| `autoclean.rs`    | nettoyage hebdomadaire : `--auto-clean`, agent launchd, timer systemd, tâche planifiée |
| `apps/`           | applications installées : un module par plateforme, désinstallation               |
| `safety.rs`       | chemins protégés, vérifiés avant toute suppression                                |
| `fs.rs`           | espace occupé (fichiers creux, liens physiques), révéler, ouvrir, seule fonction de mise à la corbeille |
| `places.rs`       | emplacements rapides, volumes et montages réseau                                  |
| `volume.rs`       | capacité d'un volume : total, utilisé, libre                                      |
| `tabs/`           | onglets des navigateurs : lister (AppleScript, fichiers de session SNSS et `jsonlz4`), enregistrer en favoris, fermer |
| `crash.rs`        | rapports de plantage : hook de `panic`, masquage, ticket GitHub prérempli            |
| `transcode.rs`    | optimisation des vidéos par lots : file, encodage, vérification, originaux mis de côté |
| `update.rs`       | recherche d'une version plus récente sur GitHub                                   |
| `util.rs`         | formatage des tailles, nombres, âges et dates                                     |
| `error.rs`        | type d'erreur commun (`relief::Error`), messages en français                      |

## Interface

| Module                                    | Rôle                                                            |
|-------------------------------------------|-----------------------------------------------------------------|
| `ui/app/`                                 | état de l'application et fenêtre : tâches de fond, barre latérale, barre du haut, écrans, dialogues, raccourcis |
| `ui/views/`                               | une vue par fichier : vue d'ensemble, explorateur, fichiers, suggestions, nettoyage, applications |
| `ui/widgets/`                             | widgets par famille : mise en page, boutons, graphiques, treemap, dialogues |
| `ui/fonts.rs`, `icons.rs`, `theme.rs`, `png.rs` | police système, icônes, palettes claire et sombre, écriture PNG |

Principes :

- **Tâches de fond.** Analyse, suggestions, nettoyage, applications et mises à jour tournent sur des threads
  nommés (`ui/app/jobs.rs`). Elles renvoient leur résultat par un canal (`Msg`) qui réveille l'interface ; le
  thread de l'interface ne bloque jamais.
- **Vues sans effets de bord.** Les vues sont découpées en fonctions courtes qui renvoient ce que l'utilisateur
  a demandé (une navigation, une action) au lieu de modifier l'état au milieu du dessin. Cette logique est
  testée sans écran.
- **Accessibilité.** Les widgets dessinés à la main déclarent leur rôle et leur libellé (`widget_info`) : les
  lecteurs d'écran les lisent, et les tests de bout en bout les retrouvent de la même façon.

## Règles de code

Vérifiées par `make check` (voir `[lints]` dans `Cargo.toml`) :

- pas de code `unsafe` (`forbid`) : les appels système passent par des crates qui l'encapsulent ;
- pas d'`unwrap` hors des tests, ni `dbg!` ni `todo!` ;
- idiomes Rust 2018, aucun avertissement de clippy, formatage `rustfmt` ;
- code et commentaires en anglais ; interface et documentation en français.
