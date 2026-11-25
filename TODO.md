# TODO

## Distribution

- [ ] Binaires téléchargeables depuis les releases GitHub pour macOS (Apple Silicon et Intel, `.dmg` contenant
      `Strata.app`), Linux (`.tar.gz` et AppImage) et Windows (`.zip` ou installeur `.msi`) : workflow GitHub
      Actions déclenché par un tag `v*`, matrice `macos-latest` / `ubuntu-latest` / `windows-latest`, réutilisant
      `make dist` et `make app-macos`.
- [ ] Signature et notarisation macOS (sinon Gatekeeper bloque au premier lancement), signature Windows.
- [ ] Icône de l'application (`.icns`, `.ico`, icône de fenêtre egui).
- [ ] CI sur chaque push : `make check` sur les trois plateformes.

## Nettoyage

- [ ] Nettoyage automatique planifié : vider la corbeille des éléments de plus de N jours, purger les caches
      au-delà d'une taille donnée. Sous-commande `strata clean --trash-older-than 30d --caches` sans interface,
      installée à la demande comme agent launchd (macOS), timer systemd utilisateur (Linux) ou tâche planifiée
      (Windows), toujours soumise à `safety.rs`.
- [ ] Cookies et données de sites des navigateurs : opt-in explicite, par navigateur et par site (garder les
      sites où l'on est connecté), navigateur fermé obligatoire.
- [ ] Corbeille Windows : afficher la taille (aujourd'hui seulement le nombre d'éléments).
- [ ] Caches supplémentaires : Gradle, Maven, Go, conda, Docker (`docker system df`), Spotify, Slack, Teams.

## Analyse

- [ ] Taille allouée sur disque en plus de la taille apparente ; dédoublonnage des liens physiques.
- [ ] Empreinte complète (BLAKE3) optionnelle pour confirmer les doublons avant suppression.
- [ ] Cache de scan pour réouvrir instantanément le dernier résultat et comparer deux analyses (ce qui a grossi).
- [ ] Exclusions configurables (motifs, dossiers) et préférences persistantes (thème, dernier dossier).
- [ ] Suggestions photo : RAW déjà développés en JPEG/HEIC, rafales quasi identiques.

## Interface

- [ ] Traduction selon la langue du système (français par défaut aujourd'hui, anglais en premier), détectée
      au lancement (`LANG` / `LC_ALL`, préférences macOS, `GetUserDefaultLocaleName` sous Windows), avec choix
      manuel dans la barre latérale ; textes extraits dans des fichiers de traduction (Fluent ou `rust-i18n`).
- [ ] Recherche globale (Cmd/Ctrl+F) et raccourcis clavier.
- [ ] Ignorer une suggestion ou un élément de façon durable.
