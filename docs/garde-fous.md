# Garde-fous

Relief supprime des fichiers : il doit être impossible de lui faire casser le système ou perdre des données
d'application, quel que soit le bouton cliqué.

## Ce qui n'est jamais touché

- **Fichiers système**, sur toutes les plateformes : `/System`, `/Library`, `/Applications`, `/usr`, `/etc`,
  `/var`, `/opt`, `/private`, `/bin`, `/boot`, `/proc`… sous macOS et Linux ; `C:\Windows`, `Program Files`,
  `ProgramData`… sous Windows. Ni les racines de disque, ni les points de montage, ni le dossier personnel
  lui-même.
- **Données d'application** : dans `~/Library` (macOS), `AppData` (Windows) ou `~/.config` (Linux), seuls les
  caches listés peuvent être vidés.
- **Secrets et configuration** : `.ssh`, `.gnupg`, `.aws`, `.kube`… et les applications installées (`.app`).
- **Éléments cachés du dossier personnel** : tout ce dont le nom commence par un point (`~/.bashrc`,
  `~/.mozilla`, `~/.thunderbird`, `~/.steam`, `~/.var`…) est protégé, sur toutes les plateformes. Seul le
  contenu des caches et corbeilles que vide l'onglet Nettoyage reste accessible : `~/.cache`,
  `~/.local/share/Trash`, `~/.npm/_cacache`, `~/.cargo/registry/cache` et `~/.Trash` (macOS). Ces dossiers
  restent visibles dans l'analyse, car ils pèsent souvent lourd.
- **Navigateurs** : cookies, mots de passe et historiques ne sont jamais touchés ; seuls les caches le sont.

## Ce que les suggestions ne proposent pas

- aucun fichier de moins de 1 Mo (marqueurs, verrous, petits caches qu'une application s'attend à trouver) ;
- rien dans un dossier caché (`~/.ollama`, `.git`…), sauf les caches de build régénérables comme `.venv` ;
- aucun lien physique supplémentaire d'un fichier déjà compté : le supprimer ne libérerait rien.

## Ce que l'onglet Fichiers évite

Un dossier personnel compte des centaines de milliers de fichiers dont on ignore souvent le rôle. L'onglet
Fichiers ne doit pas permettre de tout jeter d'un geste :

- **filtre prudent par défaut** : seuls les fichiers d'au moins 1 Go inutilisés depuis un an sont listés ;
  « Tout afficher » élargit volontairement la liste, et un clic depuis la vue d'ensemble applique seulement le
  filtre choisi ;
- **« Tout mettre à la corbeille » limité à 100 fichiers** : au-delà, le bouton est grisé et explique qu'il faut
  affiner les filtres ;
- **liste à vérifier** : dès qu'il y a plusieurs éléments (onglet Fichiers comme suggestions), le bouton rouge
  reste inactif tant que la case « J'ai vérifié la liste » n'est pas cochée.

## Nettoyage intelligent

- Le bandeau mesure seulement : rien n'est vidé avant que l'utilisateur ait vu la liste et cliqué « Nettoyer ».
- Il ne propose que la corbeille et les caches connus de l'onglet Nettoyage, jamais un fichier de l'analyse.
- Chaque élément peut être décoché ; les navigateurs cochés déclenchent un rappel de les fermer.

## Onglets des navigateurs

- la liste des onglets est **toujours enregistrée avant** de fermer quoi que ce soit, dans un fichier de favoris
  HTML daté (`~/Documents/Relief/Onglets <date>.html`) qui n'écrase jamais un fichier existant ;
- si l'enregistrement échoue, rien n'est fermé ;
- le dialogue liste les onglets et dit où sera le fichier avant le clic sur « Enregistrer et fermer » ;
- Relief ne lit les onglets que lorsque l'utilisateur le demande : macOS affiche alors sa propre demande
  d'autorisation (« Automatisation »).
- les fichiers de session des navigateurs (Windows, Linux, Firefox) sont **lus, jamais modifiés** ;
- la fermeture imite le bouton de fermeture des fenêtres (AppleScript, `WM_CLOSE` via `taskkill` sans `/F`,
  `wmctrl -c`, ou `SIGTERM` que Chromium traite comme une sortie normale) : **jamais d'arrêt forcé**, le
  navigateur enregistre son état comme d'habitude. Firefox sans `wmctrl` sous Linux n'est pas fermé.

## Optimisation des vidéos

- une vidéo ne remplace son original qu'après vérification (même durée, toutes les pistes, au moins 10 % plus
  petite) ; le fichier final n'arrive dans la bibliothèque qu'une fois complet ;
- l'original n'est jamais supprimé à ce moment : il est **déplacé** dans `Originaux remplacés (Relief)`, et
  remis en place si une étape échoue ;
- seul ce dossier peut être vidé (`safety::quarantine_purge_allowed`), après 30 jours proposés et une
  confirmation qui dit que la suppression est définitive ;
- Relief ne supprime que ses propres fichiers de travail : temporaires de `relief-videos`, copies cachées
  `.relief-part`, file d'attente dans son dossier de logs ;
- un fichier qui porte déjà le nom final n'est jamais écrasé, et le Dolby Vision n'est jamais réencodé.

## Nettoyage automatique

- il ne vide que les **caches de développement** (Homebrew, pip/uv, npm, Cargo, Xcode DerivedData, miniatures,
  dossier TEMP de Windows), qui se reconstruisent seuls ; jamais la corbeille, les navigateurs ni les documents ;
- il passe par le même `cleanup::empty`, donc par `safety::cache_root_allowed` ;
- les seuls fichiers qu'il écrit ou supprime hors des caches sont ses propres fichiers de planification
  (agent launchd, unités systemd), vérifiés par `safety::own_schedule_file` ;
- la carte de l'onglet Nettoyage dit ce qui sera vidé, avec les tailles, avant le clic sur « Activer ».

## Comment c'est garanti

- **Un seul point de passage.** Les mises à la corbeille passent toutes par `relief::fs::trash_all`, qui
  vérifie chaque chemin avec la règle de `src/safety.rs` que l'appelant lui passe. Le vidage définitif des
  caches (`relief::cleanup::empty`) n'accepte que les dossiers de cache reconnus par
  `safety::cache_root_allowed`. Une suppression demandée depuis l'arbre, le tableau, une
  suggestion ou le nettoyage est refusée pour un chemin protégé, avec un message qui le dit.
- **La corbeille d'abord.** Les fichiers vont dans la corbeille du système, après une confirmation qui liste
  les éléments. Seul le vidage des caches et de la corbeille est définitif, et le dialogue le dit avant.
- **Désinstallation prudente.** Elle n'accepte que l'application elle-même (dans un dossier Applications) et
  des dossiers placés directement dans un dossier de données connu, jamais ce dossier lui-même ni les données
  d'Apple. Si le désinstalleur officiel échoue (Windows, Linux), rien d'autre n'est supprimé.
- **Conversions non destructives.** Les scripts `ffmpeg` écrivent un nouveau fichier à côté de l'original et
  `ffmpeg -n` n'écrase jamais.
- **Testé.** Les règles de `src/safety.rs` ont leurs tests unitaires, et un scénario de bout en bout vérifie
  qu'annuler le dialogue de corbeille laisse le fichier en place.

Toute nouvelle action destructive doit passer par `src/safety.rs` (règle du dépôt, voir [Développement](developpement.md)).
