# TODO

## Distribution

- [x] Release macOS : `.dmg` universel (Apple Silicon + Intel) publié par
      `.github/workflows/release-macos.yml` à chaque tag `v*` (`make dmg UNIVERSAL=1`).
- [ ] Release Linux (`.tar.gz` et AppImage) et Windows (`.zip` ou installeur `.msi`) : un job par plateforme
      qui dépose ses fichiers dans la même release que macOS.
- [ ] Signature et notarisation macOS (sinon Gatekeeper bloque au premier lancement), signature Windows.
- [ ] Icône Windows (`.ico` dans l'exécutable) et entrée de bureau Linux.
- [ ] CI sur chaque push : `make check` sur les trois plateformes.

## Premier lancement et autorisations

- [ ] Demander les autorisations nécessaires dès le premier lancement, avec un écran d'accueil qui explique
      pourquoi : accès complet au disque sur macOS (corbeille, caches de Safari, `~/Library`), accès aux
      volumes réseau et amovibles ; sans blocage si l'utilisateur refuse (analyse partielle signalée).
- [ ] `make reset-first-run` : simuler une première utilisation en effaçant tout ce que Strata a posé sur le
      système — autorisations TCC sur macOS (`tccutil reset All <bundle id>`), préférences et caches de
      l'application, marqueur de premier lancement — avec confirmation avant d'effacer.

## Ligne de commande et agents IA

- [ ] Mode sans interface avec sortie JSON : `strata scan DOSSIER --json` (taille, espace du volume, dossiers et
      extensions les plus lourds), `strata suggest DOSSIER --json`, `strata caches --json`. Format stable et
      versionné, utilisable par des scripts et des agents IA ; socle de `strata clean` (voir Nettoyage).
- [ ] Serveur MCP (`strata mcp`, crate `rmcp`, transport stdio) en surcouche du mode JSON, pour que les agents
      de code mesurent le disque au lieu de lancer `du` et proposer des `rm -rf` :
  - outils en lecture : `scan` (renvoie un identifiant de session, l'analyse restant en mémoire), `summary`,
    `top_dirs`, `suggestions`, `cleanable_caches`, `disk_space`, `list_apps` ;
  - un seul outil d'écriture, `move_to_trash(paths)` : toujours filtré par `safety.rs`, confirmation demandée
    à l'utilisateur (elicitation MCP) ; jamais de vidage définitif ni de désinstallation par un agent ;
  - dossiers autorisés configurables, et avertissement dans le README : les chemins et noms de fichiers
    partent vers le fournisseur du modèle.

## Nettoyage

- [ ] Nettoyage automatique planifié : vider la corbeille des éléments de plus de N jours, purger les caches
      au-delà d'une taille donnée. Sous-commande `strata clean --trash-older-than 30d --caches` sans interface,
      installée à la demande comme agent launchd (macOS), timer systemd utilisateur (Linux) ou tâche planifiée
      (Windows), toujours soumise à `safety.rs`.
- [ ] Cookies et données de sites des navigateurs : opt-in explicite, par navigateur et par site (garder les
      sites où l'on est connecté), navigateur fermé obligatoire.
- [ ] Corbeille Windows : afficher la taille (aujourd'hui seulement le nombre d'éléments).
- [ ] Caches supplémentaires : Gradle, Maven, Go, conda, Docker (`docker system df`), Spotify, Slack, Teams.

## Applications

- [ ] Tester la désinstallation sous Windows et Linux sur de vraies machines (le code compile et passe clippy
      sur ces cibles, mais n'a été exécuté que sous macOS).
- [ ] Vraies icônes des applications (`.icns` sur Mac, icône de l'exécutable sous Windows, thème d'icônes Linux).
- [ ] Applications installées par Homebrew Cask : passer par `brew uninstall --cask --zap`.
- [ ] Date de dernière utilisation (métadonnées Spotlight sur Mac) pour repérer les applications oubliées.
- [ ] Restes plus profonds sur Mac : `Group Containers`, extensions et services système, avec confirmation dédiée.

## Analyse

- [x] Espace réellement occupé (blocs alloués des fichiers creux) et liens physiques comptés une fois (Unix).
- [ ] Espace occupé sous Windows (`GetCompressedFileSizeW`, aujourd'hui taille apparente).
- [ ] Afficher la taille apparente à côté de l'espace occupé quand elles diffèrent beaucoup (fichiers creux).
- [ ] Fichiers iCloud évincés (« dataless ») : 0 octet local, aujourd'hui comptés à leur taille apparente.
- [ ] Espace libre de chaque disque et partage de la barre latérale sur l'accueil, mesuré en tâche de fond
      (un partage réseau injoignable ne doit pas figer l'interface).
- [ ] Empreinte complète (BLAKE3) optionnelle pour confirmer les doublons avant suppression.
- [ ] Cache de scan pour réouvrir instantanément le dernier résultat et comparer deux analyses (ce qui a grossi).
- [ ] Exclusions configurables (motifs, dossiers) et préférences persistantes (thème, dernier dossier).
- [ ] Suggestions photo : RAW déjà développés en JPEG/HEIC, rafales quasi identiques.

## Interface

Objectif : le niveau d'une application soignée utilisée au quotidien par des gens exigeants (références :
Finder, Linear, Raycast, DaisyDisk). L'interface actuelle est fonctionnelle mais pas encore à ce niveau.

- [x] Police système en plusieurs graisses (SF Pro, Segoe UI Variable, Inter), icônes vectorielles Phosphor.
- [x] Barre de titre intégrée sur macOS, barre latérale repliable (⌘B, automatique sur fenêtre étroite).
- [x] Dossier personnel analysé au lancement, sélecteur de dossier permanent dans la barre du haut.
- [x] Animations discrètes : sélection de la navigation, fondu des vues, apparition de la treemap, toasts.
- [x] États : progression de l'analyse, squelettes de chargement, états vides, accès refusé avec l'action à faire.
- [x] Treemap avec légende ; dossier parent au clavier (⌫, ⌘↑) ; raccourcis ⌘1–5, ⌘O, ⌘R, ⌘F.
- [x] Icône d'application dessinée (fenêtre et `.app`) et fenêtre « À propos ».
- [ ] Revue de design complète : grille d'espacement 4/8 px, contrastes AA vérifiés en clair et en sombre,
      densité des tableaux, comportement en très petite fenêtre.
- [ ] Chiffres tabulaires pour aligner les tailles (egui n'active pas encore les variantes OpenType).
- [ ] Barre de titre intégrée sous Windows.
- [ ] Zoom animé de la treemap (agrandissement de la tuile cliquée) et retour arrière animé.
- [ ] Traduction selon la langue du système (français par défaut aujourd'hui, anglais en premier), détectée
      au lancement (`LANG` / `LC_ALL`, préférences macOS, `GetUserDefaultLocaleName` sous Windows), avec choix
      manuel dans la barre latérale ; textes extraits dans des fichiers de traduction (Fluent ou `rust-i18n`).
- [ ] Recherche globale dans tout l'arbre (pas seulement le tableau de fichiers).
- [ ] Ignorer une suggestion ou un élément de façon durable.
