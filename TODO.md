# TODO

## Distribution

- [x] Release macOS : `.dmg` universel (Apple Silicon + Intel) publié par
      `.github/workflows/release-macos.yml` à chaque tag `v*` (`make dmg UNIVERSAL=1`).
- [ ] Release Linux (`.tar.gz` et AppImage) et Windows (`.zip` ou installeur `.msi`) : un job par plateforme
      qui dépose ses fichiers dans la même release que macOS.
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

Objectif : le niveau d'une application soignée utilisée au quotidien par des gens exigeants (références :
Finder, Linear, Raycast, DaisyDisk). L'interface actuelle est fonctionnelle mais pas encore à ce niveau.

- [ ] Revue de design complète : grille d'espacement 4/8 px, hiérarchie typographique, densité, alignements,
      cohérence des rayons et des ombres, contrastes AA vérifiés en clair et en sombre.
- [ ] Police d'interface embarquée (Inter ou la police système) avec chiffres tabulaires pour les tailles.
- [ ] Jeu d'icônes vectorielles cohérent (Phosphor ou Lucide) à la place des emojis.
- [ ] Barre de titre intégrée sur macOS (contenu sous la barre, boutons de fenêtre natifs) et équivalent Windows.
- [ ] Animations discrètes : transitions de vue, zoom de la treemap, apparition des cartes, progression.
- [ ] États soignés : écran d'accueil, chargement (squelettes), vide, erreur, accès refusé avec l'action à faire.
- [ ] Treemap : fil d'Ariane intégré, légende, libellés lisibles, survol plus riche, retour arrière au clavier.
- [ ] Mise en page adaptative aux petites fenêtres ; barre latérale repliable.
- [ ] Icône d'application dessinée et écran « À propos ».
- [ ] Traduction selon la langue du système (français par défaut aujourd'hui, anglais en premier), détectée
      au lancement (`LANG` / `LC_ALL`, préférences macOS, `GetUserDefaultLocaleName` sous Windows), avec choix
      manuel dans la barre latérale ; textes extraits dans des fichiers de traduction (Fluent ou `rust-i18n`).
- [ ] Recherche globale (Cmd/Ctrl+F) et raccourcis clavier.
- [ ] Ignorer une suggestion ou un élément de façon durable.
