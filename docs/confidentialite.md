# Confidentialité

Relief analyse le disque **en local**. Il n'a ni compte, ni télémétrie, ni statistiques d'usage, ni rapport de
plantage envoyé automatiquement.

## La seule requête réseau : les mises à jour

Au lancement, Relief envoie une requête anonyme à l'API publique de GitHub
(`api.github.com/repos/florent-haffner/Relief/releases/latest`) pour savoir s'il existe une version plus
récente.

- **Ce qui part** : l'adresse IP de la machine (inévitable pour toute connexion) et un en-tête `User-Agent`
  `Relief/<version>`. Rien sur la machine, le disque, les fichiers ou l'utilisateur.
- **Ce qui revient** : le numéro de la dernière version. La page ouverte au clic est construite par Relief à
  partir de ce numéro, pas à partir d'une adresse fournie par le serveur.
- **Hors ligne** : rien ne s'affiche et rien ne bloque ; la vérification recommence au lancement suivant.
- **Pour la désactiver** : lancer Relief avec `--no-update-check`, ou définir la variable d'environnement
  `RELIEF_NO_UPDATE_CHECK=1`. Elle n'a jamais lieu pendant les tests ni avec `--screenshot`.

## Nettoyage automatique

Activé, il écrit seulement un fichier de planification (`~/Library/LaunchAgents/…` sur macOS,
`~/.config/systemd/user/…` sur Linux, une tâche « Relief » sur Windows) et le résultat de chaque passage
(date, espace libéré) dans `~/Library/Logs/Relief`, `~/.local/state/relief` ou `%LOCALAPPDATA%\Relief`. Rien
n'est envoyé nulle part.

## Onglets des navigateurs

La liste des onglets (adresses et titres) n'est lue que lorsque tu cliques sur « Ranger les onglets », et ne
quitte jamais la machine : elle est seulement enregistrée dans `~/Documents/Relief`. Sous Windows et Linux, et pour
Firefox partout, elle vient du fichier de session que le navigateur tient sur le disque, lu sans être modifié.

## Plantages

Si Relief plante, il écrit un rapport sur la machine, dans `~/Library/Logs/Relief/crashes` (macOS),
`%LOCALAPPDATA%\Relief\crashes` (Windows) ou `~/.local/state/relief/crashes` (Linux) : version, système,
message d'erreur, endroit du code, dernière tâche lancée. Rien n'est envoyé. Au lancement suivant, Relief
montre ce rapport, dossier personnel et nom d'utilisateur masqués, et propose de le signaler : le bouton ouvre
un ticket GitHub prérempli que l'on relit et envoie soi-même, ou copie le rapport. Ignoré ou signalé, il n'est
plus proposé (le fichier reste, renommé en `… .vu.txt`). « Signaler un bug… » dans « À propos » ouvre un ticket
vide qui ne contient que la version et le système.

## Outils externes

`ffprobe`, s'il est installé, lit les métadonnées des vidéos en local. Les scripts `ffmpeg` proposés ne sont
jamais lancés par Relief : on les lit et on les exécute soi-même.
