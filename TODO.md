# TODO

## En priorité

- [ ] **Refactoring : doublons et code inutilisé**, sans changer le comportement et avec prudence (rien n'est
      supprimé sans avoir vérifié qu'il ne sert vraiment nulle part : oublis possibles, usages indirects, options
      en ligne de commande, tests). À faire en session accompagnée, pas en tâche automatique.
  - Doublons apparus ces derniers jours : vues de l'interface, recherche de mise à jour (`update.rs`) et
    installation (`selfupdate.rs`), nettoyage des navigateurs (`privacy.rs`) et des caches (`cleanup.rs`),
    scripts d'installation (`install_app.sh`, `install-linux.sh`), listes de noms de caches, agents HTTP, appels
    à `lsregister`. Ne factoriser que ce qui est vraiment identique.
  - Code inutilisé : fonctions, champs, messages et widgets restés des anciennes vues (Nettoyage, bannière,
    fenêtre « À propos »), clés de traduction sans usage, dépendances Cargo (`cargo machete`), scripts plus
    appelés. Lister d'abord, faire valider, puis retirer.
  - `make check` vert et captures identiques avant / après.

## Distribution

- [x] Renommer Strata en **Relief** (26 novembre 2026) : « Strata » était déjà pris (crate `strata`,
      gestionnaire de fichiers lgse/strata, marques STRATA pour des logiciels). Descripteur : « Relief — Analyse
      et nettoyage du disque » / « Disk Space & Cleanup ». Code, binaire, identifiant `io.github.…relief`, URL de
      mise à jour et doc renommés ; l'ancienne tâche planifiée `…strata.auto-clean` est retirée et remplacée au
      lancement. Les dossiers créés sous l'ancien nom (`~/Documents/Strata`, journaux, « Originaux remplacés
      (Strata) ») ne sont pas repris.
- [ ] Marques et domaines pour Relief : vérifier INPI et EUIPO (marque américaine RELIEF 90252354
      abandonnée) ; `relief.app` et `getrelief.app` pris, **`relief.dev` et `reliefdisk.app` libres** (vérifié
      le 26 novembre 2026). Aucune app « Relief » d'analyse de disque ; l'App Store est occupé par des apps de
      dettes et de bien-être.
- [x] Release macOS : `.dmg` universel (Apple Silicon + Intel) publié par
      `.github/workflows/release-macos.yml` à chaque tag `v*` (`make dmg UNIVERSAL=1`).
- [x] Release Linux (AppImage et `.tar.gz`, x86_64 et ARM64) et Windows (`.zip`) dans la même release que macOS
      (`.github/workflows/release.yml`). À valider au premier tag : ces jobs n'ont pas encore tourné.
- [x] Signature Developer ID et notarisation macOS prêtes dans le workflow et le Makefile, actives dès que les
      secrets existent (voir README).
- [ ] Compte Apple Developer (99 $/an) et secrets `MACOS_*` / `NOTARY_*` dans le dépôt.
- [ ] Signature Windows : SignPath Foundation (gratuit pour l'open source, sur candidature) ou Azure Trusted
      Signing (~10 $/mois) ; d'ici là, SmartScreen avertit au premier lancement.
- [x] Installation Linux en une ligne (`scripts/install-linux.sh`, copiée depuis le README) : dernière version,
      empreinte vérifiée, `~/.local/bin` et entrée de menu ; testée dans un conteneur Ubuntu 24.04 (ARM64).
- [x] Avis de licence des dépendances (`THIRD_PARTY_LICENSES.html`, cargo about) joints à tous les paquets et
      embarqués dans l'exécutable (« À propos › Licences des composants ») ; la CI vérifie qu'ils suivent
      Cargo.lock. Licence de plus que prévu : CDLA-Permissive-2.0 (certificats racines de webpki-roots), permissive.
- [x] Installateur Windows (Inno Setup, `packaging/windows/relief.iss`) : sans droits administrateur, menu
      Démarrer, désinstallation, une nouvelle version remplace l'ancienne ; compilé par la CI et la release.
- [ ] Tester l'installateur Windows sur une vraie machine (installation, mise à jour par-dessus, mise à jour
      intégrée qui suit dans « Applications installées », désinstallation).
- [ ] `winget`, paquets Linux (`.deb`, Flathub), Homebrew Cask.
- [ ] AppImage autonome (GTK embarqué avec linuxdeploy) si GTK 3 absent pose problème.
- [x] Icône Windows (`.ico` dans l'exécutable, `build.rs`) et entrée de bureau Linux (`packaging/linux`).
- [x] Vérification des mises à jour au lancement (API GitHub, annonce dans la barre latérale et « À propos »).
- [x] Mises à jour : réglage persistant pour la désactiver (Réglages, `settings.json`).
- [x] Mises à jour : téléchargement + installation en un clic (`src/selfupdate.rs`) : fichier de la plateforme,
      empreinte SHA-256 vérifiée, remplacement en place (`Relief.app`, AppImage ou binaire, `Relief.exe`), puis
      redémarrage. Testé sur macOS (image disque locale) ; Linux et Windows à tester sur de vraies machines.
- [ ] Release v0.2.0 incomplète : la CI a échoué sur macOS et Windows (tests), seuls les fichiers Linux sont
      publiés. À republier (v0.2.1) pour que macOS et Windows aient leur fichier et puissent se mettre à jour.
- [x] CI à la demande (27 novembre 2026) : formatage, clippy et tests sur les trois plateformes
      (`.github/workflows/ci.yml`, `gh workflow run ci.yml`), plus rien ne compile à chaque push ; les binaires
      ne sont construits qu'au push manuel d'un tag (`release.yml`).
- [ ] Ne poser un tag qu'une fois la CI (lancée à la main) verte sur les trois systèmes pour ce commit (le 27 novembre 2026,
      v0.2.0 et v0.2.1 sont parties avec des tests en échec sous Windows et macOS : releases incomplètes).
      Le workflow de release le vérifie lui-même (`gh run list --commit <sha> --workflow ci.yml`, ou
      `workflow_run` après la CI) et refuse un tag dont la CI a échoué ou n'est pas terminée ; le dire aussi dans
      `docs/distribution.md`.

## Premier lancement et autorisations

- [ ] Demander les autorisations nécessaires dès le premier lancement, avec un écran d'accueil qui explique
      pourquoi : accès complet au disque sur macOS (corbeille, caches de Safari, `~/Library`), accès aux
      volumes réseau et amovibles ; sans blocage si l'utilisateur refuse (analyse partielle signalée).
- [ ] `make reset-first-run` : simuler une première utilisation en effaçant tout ce que Relief a posé sur le
      système — autorisations TCC sur macOS (`tccutil reset All <bundle id>`), préférences et caches de
      l'application, marqueur de premier lancement — avec confirmation avant d'effacer.

## Ligne de commande et agents IA

- [ ] Mode sans interface avec sortie JSON : `relief scan DOSSIER --json` (taille, espace du volume, dossiers et
      extensions les plus lourds), `relief suggest DOSSIER --json`, `relief caches --json`. Format stable et
      versionné, utilisable par des scripts et des agents IA ; socle de `relief clean` (voir Nettoyage).
- [ ] Serveur MCP (`relief mcp`, crate `rmcp`, transport stdio) en surcouche du mode JSON, pour que les agents
      de code mesurent le disque au lieu de lancer `du` et proposer des `rm -rf` :
  - outils en lecture : `scan` (renvoie un identifiant de session, l'analyse restant en mémoire), `summary`,
    `top_dirs`, `suggestions`, `cleanable_caches`, `disk_space`, `list_apps` ;
  - un seul outil d'écriture, `move_to_trash(paths)` : toujours filtré par `safety.rs`, confirmation demandée
    à l'utilisateur (elicitation MCP) ; jamais de vidage définitif ni de désinstallation par un agent ;
  - dossiers autorisés configurables, et avertissement dans le README : les chemins et noms de fichiers
    partent vers le fournisseur du modèle.

## Nettoyage

- [x] Nettoyage automatique hebdomadaire des caches de développement (`Relief --auto-clean`, agent launchd,
      timer systemd utilisateur, tâche planifiée Windows), activé d'un bouton dans Nettoyage, rappelé dans
      Suggestions.
- [ ] Tester l'activation réelle sur les trois systèmes (launchctl, systemctl --user, schtasks) : seul le format
      des fichiers est vérifié par les tests.
- [ ] Nettoyage automatique de la corbeille (éléments de plus de 30 jours : dates fiables sous Linux via
      `Trash/info`, à défaut conseiller l'option du Finder « Supprimer les éléments après 30 jours »).
- [ ] Choisir la fréquence (chaque jour, semaine, mois) et les caches inclus, avec les préférences.
- [x] Historique, cookies et données de sites, onglets restaurés des navigateurs (`src/privacy.rs`) : opt-in
      par navigateur et par catégorie sur la vue d'ensemble, navigateur fermé obligatoire, fichiers entiers
      seulement (jamais mots de passe, favoris, extensions, remplissage automatique).
- [x] Fichiers temporaires inutilisés depuis une semaine (`src/temp.rs`), sur les trois systèmes, sans toucher aux
      extensions. À tester sur de vraies machines Linux et Windows.
- [x] « Cookies et données de sites » épargne les données des extensions ; les bases qui mélangent sites et
      extensions (`Local Storage`, `Service Worker`…) restent entières.
- [ ] Garder les cookies de sites choisis (connexions) : demande d'éditer les bases SQLite (`rusqlite`).
- [x] Historique de Firefox et icônes des sites (`src/firefox.rs`, `rusqlite`) : copie préalable gardée 7 jours,
      favoris comparés avant de valider ; Firefox est fermé au clic sur Nettoyer. À tester sur un vrai profil.
- [ ] Données de Safari (protégées par macOS) : aujourd'hui laissées au navigateur.
- [ ] Tester l'effacement des données des navigateurs sur de vraies machines (Chrome, Edge, Brave, Firefox sur
      les trois systèmes) : sur ce Mac, l'accès aux profils est refusé sans « Accès complet au disque ».
- [ ] Corbeille Windows : afficher la taille (aujourd'hui seulement le nombre d'éléments).
- [ ] Caches supplémentaires : Gradle, Maven, Go, conda, Docker (`docker system df`), Spotify, Slack, Teams.

## Navigateurs

- [x] macOS : « Ranger les onglets » dans Nettoyage (`src/tabs/`) pour Safari, Chrome, Edge, Brave, Arc,
      Vivaldi, Opera et Chromium, via AppleScript : liste lue, enregistrée en fichier de favoris HTML daté dans
      `~/Documents/Relief`, confirmation, puis fermeture des fenêtres. Rien n'est fermé si l'enregistrement
      échoue.
- [x] Firefox (toutes plateformes) : liste lue dans `sessionstore-backups/recovery.jsonlz4` (LZ4 décodé sans
      dépendance), puis Firefox quitte (AppleScript `quit` sur Mac).
- [x] Windows : sessions Chromium (`User Data\<profil>\Sessions\Session_*`, format SNSS rejoué, profils
      ouverts lus dans `Local State`), processus trouvés par `tasklist`, fermeture par `taskkill` sans `/F`
      (`WM_CLOSE` sur les fenêtres).
- [x] Linux : mêmes sessions (paquets natifs, Flatpak et Snap), processus lus dans `/proc`, fenêtres fermées par
      `wmctrl -c` ; sans `wmctrl` (ou sous Wayland pur), `SIGTERM` pour les navigateurs Chromium et message
      d'explication pour Firefox.
- [ ] Tester sur de vraies machines : rien n'a été exécuté hors macOS, et sur ce Mac la lecture des sessions n'a
      été testée que sur des fichiers fabriqués (macOS protège les dossiers de Chrome et Firefox). À vérifier :
      autorisation « Automatisation », Arc et Opera (dictionnaires AppleScript différents), sessions chiffrées
      (format SNSS version 5) et leur fréquence, comportement de `taskkill` avec les processus d'arrière-plan.
- [ ] Session restaurée au relancement : un navigateur réglé pour « reprendre là où on s'était arrêté » rouvre
      les onglets fermés sous Windows et Linux (et Firefox partout). Le dire est fait ; proposer de désactiver
      ce réglage, sans toucher aux fichiers du navigateur.
- [ ] Linux sous Wayland : fermer Firefox proprement sans `wmctrl` (D-Bus du bureau, extension GNOME…).
- [ ] Profils multiples de Firefox ouverts en même temps : seul le plus récent est lu aujourd'hui.
- [ ] Afficher le nombre d'onglets et la mémoire de chaque navigateur avant de demander (sans déclencher
      l'autorisation macOS tant que l'utilisateur n'a rien demandé).

## Applications

- [ ] Tester la désinstallation sous Windows et Linux sur de vraies machines (le code compile et passe clippy
      sur ces cibles, mais n'a été exécuté que sous macOS).
- [ ] Vraies icônes des applications (`.icns` sur Mac, icône de l'exécutable sous Windows, thème d'icônes Linux).
- [ ] Applications installées par Homebrew Cask : passer par `brew uninstall --cask --zap`.
- [ ] Date de dernière utilisation (métadonnées Spotlight sur Mac) pour repérer les applications oubliées.
- [ ] Restes plus profonds sur Mac : `Group Containers`, extensions et services système, avec confirmation dédiée.

## Vidéos

- [x] Réencodage HEVC réglé pour la lecture partout et selon la résolution (`src/suggest/video.rs`, détail
      dans `docs/measurements.md`) : 4:2:0 Main/Main 10, CRF et débit maximal par tranche (720p, 1080p, 4K), HDR10
      et HLG conservés, Dolby Vision écarté, désentrelacement, son copié ou en AAC (5.1 gardé), sous-titres
      conservés (MKV pour les sous-titres image). Vérifié avec ffmpeg 9 sur des vidéos d'essai
      (`cargo test real_ffmpeg -- --ignored`).
- [ ] Encodage matériel en option (VideoToolbox, NVENC, Quick Sync) : 10 à 20 fois plus rapide, mais fichiers
      plus gros à qualité égale.
- [ ] Après l'encodage, comparer la taille : si le fichier réencodé n'est pas nettement plus petit, le dire
      (et ne jamais proposer de supprimer l'original sans comparaison).
- [ ] Tester sur de vraies vidéos : iPhone (HEVC Dolby Vision, HLG), caméras 4:2:2, Blu-ray (PGS, TrueHD),
      DVD (576i, anamorphose), et la lecture sur une télé, Plex, Android et VLC.
- [x] **Optimisation par lots** (séries, bibliothèque Plex sur un NAS) : « Optimiser automatiquement… » dans la
      carte des vidéos (`src/transcode.rs`, `src/ui/app/videos.rs`). Encodage sur l'ordinateur dans un dossier
      temporaire local, vérification (durée, pistes, ≥ 10 % de gain), copie cachée puis remplacement sous le
      même nom en `.mp4`, originaux déplacés dans « Originaux remplacés (Relief) » avec un `.plexignore`,
      vidage proposé après 30 jours avec confirmation. Logiciel par défaut, matériel en option
      (VideoToolbox testé ; NVENC et Quick Sync non testés). Progression dans les Suggestions et la barre
      latérale, arrêt après la vidéo en cours ou tout de suite, reprise au lancement suivant, ordinateur
      gardé éveillé (macOS). Seuil des suggestions vidéo abaissé à 200 Mo (épisodes en 720p).
- [ ] Tester sur le vrai NAS : débit du partage pendant l'encodage, épisodes de plusieurs Go, Plex qui
      réindexe le `.mp4` et ignore bien le dossier des originaux (`.plexignore` sur plusieurs niveaux).
- [ ] Choisir un dossier à optimiser sans l'analyser entièrement (aujourd'hui : analyser le dossier, puis la
      carte des vidéos des Suggestions).
- [x] Pendant le lot : temps restant et heure de fin, débit (Go de vidéo par heure) et sa courbe, place gagnée
      et taux de compression, sur la vue d'ensemble et dans la barre latérale.
- [ ] Estimer la durée totale avant de lancer (vitesse mesurée sur les premières secondes).
- [ ] Garder l'ordinateur éveillé aussi sous Windows et Linux (`SetThreadExecutionState`, `systemd-inhibit`).
- [ ] Mettre en pause sans perdre l'encodage en cours (aujourd'hui « Arrêter maintenant » le recommence).
- [ ] **Livrer ffmpeg et ffprobe avec Relief**, pour ne rien avoir à installer en plus : deux exécutables à côté
      de Relief (pas de bibliothèques liées : Relief reste MIT / Apache-2.0, et un plantage de ffmpeg ne
      l'emporte pas), ceux du système en repli. À côté du code (`video::tool`, qui chercherait d'abord là) :
  - Version : GPL avec `libx265` (encodage logiciel conservé ; licence et code source exact à fournir) ou LGPL
    sans (encodeurs matériels seulement, et `hevc_amf` d'AMD n'est pas géré). Brevets HEVC à regarder.
  - Taille à mesurer : Relief fait 15 Mo, ffmpeg complet bien plus, en double dans le `.dmg` universel ;
    compilation réduite aux formats utiles à étudier.
  - CI : version et SHA-256 fixés pour les cinq cibles, signature et notarisation macOS, avis de licence joints,
    suivi des failles de ffmpeg.
  - Autre piste : bouton « Installer ffmpeg » dans Réglages (téléchargement vérifié, paquet léger).
- [ ] `docs/privacy.md` ne parle que des scripts `ffmpeg` à lancer soi-même : ajouter que Relief lance lui-même
      `ffmpeg` pour l'optimisation par lots (`src/transcode.rs`).

## Fichiers

- [x] Garde-fous : filtre prudent par défaut (≥ 1 Go, inutilisés depuis un an), « Tout mettre à la corbeille »
      limité à 100 fichiers, case « J'ai vérifié la liste » obligatoire pour plusieurs éléments.
- [ ] Dire ce qu'est un fichier inconnu avant de le supprimer : explication des fichiers connus (`Docker.raw` =
      disque virtuel de Docker, bibliothèque Photos, sauvegardes iPhone, `.vmdk`…), application qui l'a créé
      quand on peut la retrouver, et avertissement « ne pas supprimer sans savoir » sur les gros fichiers non
      identifiés.

## Analyse

- [x] Espace réellement occupé (blocs alloués des fichiers creux) et liens physiques comptés une fois (Unix).
- [ ] Espace occupé sous Windows (`GetCompressedFileSizeW`, aujourd'hui taille apparente).
- [ ] Afficher la taille apparente à côté de l'espace occupé quand elles diffèrent beaucoup (fichiers creux).
- [ ] Fichiers iCloud évincés (« dataless ») : 0 octet local, aujourd'hui comptés à leur taille apparente.
- [ ] Espace libre de chaque disque et partage de la barre latérale sur l'accueil, mesuré en tâche de fond
      (un partage réseau injoignable ne doit pas figer l'interface).
- [x] Doublons confirmés sur le contenu complet (SHA-256), et fichier modifié depuis l'analyse refusé à la
      mise à la corbeille (27 novembre 2026).
- [ ] Cache de scan pour réouvrir instantanément le dernier résultat et comparer deux analyses (ce qui a grossi).
- [x] Préférences persistantes : thème, vérification des mises à jour, options d'analyse.
- [ ] Exclusions configurables (motifs, dossiers) et dernier dossier analysé.
- [ ] Suggestions photo : RAW déjà développés en JPEG/HEIC, rafales quasi identiques.

## Plantages et signalement de bugs

- [x] Rapport de plantage local (`src/crash.rs`) : un `panic` hook écrit version, système, message, endroit du
      code, fil, dernière tâche et pile d'appels dans `<dossier de logs>/crashes`, sans rien envoyer.
- [x] Au lancement suivant : « Relief s'est fermé de façon inattendue », rapport affiché avec le dossier
      personnel et le nom d'utilisateur masqués, puis « Signaler sur GitHub… » (ticket prérempli, tronqué si
      trop long), « Copier le rapport » ou « Ignorer » ; proposé une seule fois.
- [x] « Signaler un bug… » dans « À propos » : ticket avec un modèle (ce qui se passe, ce qui devrait se passer,
      étapes) et la version du système. `Relief --crash-test` pour vérifier le tout.
- [ ] Pile d'appels lisible dans les versions publiées : aujourd'hui les symboles sont retirés (`strip`), seul
      l'endroit du code est utile. Publier les symboles à part (`.dSYM`, `.pdb`) ou garder des tables légères.
- [ ] Masquer aussi les noms de fichiers que contiendrait un message d'erreur (aujourd'hui seuls le dossier
      personnel et le nom d'utilisateur le sont).
- [ ] Plantage dans une tâche de fond : l'interface continue, mais la tâche ne répond jamais (indicateur qui
      tourne). Le détecter et l'annoncer tout de suite plutôt qu'au lancement suivant.
- [ ] Entrée « Signaler un bug… » dans le menu de l'application.
- [ ] Journal des actions destructives (mises à la corbeille, vidages, désinstallations, onglets fermés) pour
      expliquer un rapport et rassurer l'utilisateur sur ce qui a été fait.
- [x] Mentionner tout cela dans `docs/privacy.md`.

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
- [x] Nouveau design minimaliste (27 novembre 2026) : noirs profonds ou blanc cassé, gris chauds, accent
      bordeaux ; cartes « verre » translucides sur une lueur d'ambiance, sans flou système (identique sur les
      trois plateformes). Quatre sections : Vue d'ensemble (système), Analyse (emplacement choisi, onglets
      Aperçu · Explorateur · Fichiers · Suggestions), Applications, Réglages (avec À propos).
- [x] Icône aux couleurs de l'interface : lignes crème sur bordeaux (clair), rosé sur noir chaud (sombre) ;
      le Dock suit l'apparence du système (`Assets.car`), la fenêtre suit le thème.
- [x] `make run` / `make install` : la nouvelle version quitte l'ancienne et prend sa place
      (`/Applications/Relief.app`, `~/.local` sous Linux), une seule icône dans le Dock ou le lanceur.
      Les autres copies sont supprimées (`dist/`, `target/`, corbeille) ou oubliées par le système
      (anciennes images disque, ancien nom Strata).
- [x] Signature stable en développement (`make dev-certificate`, certificat auto-signé) pour garder l'accès complet
      au disque d'une version à l'autre : la signature ad hoc change à chaque compilation, il fallait le
      réaccorder à chaque `make install`.
- [ ] Signature Developer ID des versions publiées : sans elle, une mise à jour perd sans doute ces autorisations.
- [ ] Revue de design complète : grille d'espacement 4/8 px, contrastes AA vérifiés en clair et en sombre,
      densité des tableaux, comportement en très petite fenêtre.
- [ ] Chiffres tabulaires pour aligner les tailles (egui n'active pas encore les variantes OpenType).
- [ ] Barre de titre intégrée sous Windows.
- [ ] Zoom animé de la treemap (agrandissement de la tuile cliquée) et retour arrière animé.
- [x] **Ce soir, avant la traduction — garder les réglages des extensions** au nettoyage des navigateurs
      (`src/privacy.rs`, « Cookies et données de sites ») : les dossiers entiers effacés contiennent aussi les
      données des extensions (Chromium : origines `chrome-extension_*` dans `Local Storage`, `IndexedDB`,
      `Service Worker` ; Firefox : `moz-extension+++*` dans `storage/default`). N'effacer que les origines de
      sites, jamais celles des extensions (ni `Local Extension Settings`, `Sync Extension Settings`), et le
      vérifier par un test.
- [x] Traduction (27 novembre 2026) : français (source), anglais, italien et allemand, forme de politesse
      partout. Langue du système si elle est traduite, sinon anglais ; choix manuel dans Réglages
      (`settings.json`). Le texte français du code sert de clé (`tr` / `trf`, `src/i18n.rs`), catalogues dans
      `locales/*.json`, test qui vérifie qu'aucun texte ne manque. Unités, séparateurs et dates selon la langue.
- [ ] Langues suivantes : espagnol, puis mandarin (il faudra embarquer une police CJK, les polices actuelles
      n'ont pas les idéogrammes).
- [ ] Faire relire les traductions italienne et allemande par quelqu'un dont c'est la langue.
- [ ] Vrais pluriels dans toutes les langues (aujourd'hui « élément(s) », « item(s) »…).
- [ ] Traduire aussi les messages du script `scripts/install-linux.sh` et de la ligne de commande
      (`--help`, `--auto-clean`), aujourd'hui en français.
- [ ] Recherche globale dans tout l'arbre (pas seulement le tableau de fichiers).
- [ ] Ignorer une suggestion ou un élément de façon durable.

## Plus tard : ouverture à une communauté

Pas prioritaire : seulement si le projet attire des contributeurs au-delà du cercle actuel.

- [ ] Réécrire la documentation (README, TODO, notes de release) en anglais, langue commune des projets libres,
      en gardant éventuellement une version française.
- [x] Interface dans la langue du système : voir la section Interface.
- [ ] Petit lien de soutien discret (Buy Me a Coffee, Ko-fi ou GitHub Sponsors) : `.github/FUNDING.yml`, une ligne
      dans le README et dans la fenêtre « À propos ». Jamais de fenêtre qui s'ouvre seule ni de rappel insistant :
      le logiciel reste gratuit et complet.
