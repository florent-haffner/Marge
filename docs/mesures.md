# Mesures et suggestions

## Comment les tailles sont comptées

- **Espace réellement occupé.** Un fichier creux (le disque virtuel `Docker.raw` annonce 1,8 To pour quelques
  dizaines de Go écrits) compte ses blocs alloués : Relief retient le plus petit de la taille apparente et des
  blocs alloués. Quand un système de fichiers (souvent réseau) n'annonce aucun bloc, la taille apparente est
  gardée.
- **Liens physiques comptés une fois.** Un fichier joignable par plusieurs chemins n'est compté que la première
  fois qu'on le rencontre.
- **Liens symboliques non suivis**, pour ne pas compter deux fois ni sortir du dossier analysé.
- **Limites actuelles** :
  - sous Windows, c'est encore la taille apparente ;
  - les clones APFS (copies qui partagent leurs blocs) sont comptés à chaque copie ;
  - les fichiers iCloud évincés sont comptés à leur taille apparente alors qu'ils n'occupent rien en local.
- **Espace libre.** C'est celui que le système annonce. Sur macOS, il n'inclut pas l'espace « purgeable » que
  le Finder ajoute. La carte « Espace disque » est relue toutes les 5 secondes pour refléter l'espace libéré.
- **Dates.** Sur les volumes montés en `noatime` et sur beaucoup de partages réseau, la date de dernière
  ouverture n'est pas fiable : les suggestions retiennent toujours la plus récente des dates de modification et
  d'ouverture.

## D'où viennent les suggestions

| Suggestion                         | Critère                                                                            |
|------------------------------------|------------------------------------------------------------------------------------|
| Vidéos à recompresser (H.265/HEVC) | ≥ 200 Mo ; codec et débit par pixel lus par `ffprobe` s'il est installé, sinon estimation d'après l'extension |
| Doublons                           | ≥ 1 Mo, même taille et même empreinte du début, du milieu et de la fin du fichier  |
| Gros fichiers oubliés              | > 100 Mo, ni modifiés ni ouverts depuis 2 ans                                      |
| Valeurs aberrantes                 | > 3 écarts-types en taille logarithmique dans leur catégorie, inutilisées depuis 6 mois |
| Caches et artefacts de build       | `node_modules`, `target/`, `.venv`, `__pycache__`, DerivedData… à côté d'un projet |
| Installeurs et images disque       | `.dmg`, `.pkg`, `.iso`, `.msi`… déjà utilisés                                      |
| Conversions sans perte             | WAV, AIFF, BMP, TIFF                                                               |
| Fichiers à compresser              | gros journaux et CSV                                                               |
| Fichiers temporaires               | `.tmp`, `.part`, `.crdownload`, `.bak`… de plus d'une semaine                      |

Toutes les suggestions passent par le même filtre (`src/suggest/mod.rs`) qui applique les
[garde-fous](garde-fous.md) : taille minimale de 1 Mo, pas de dossier caché, pas de chemin protégé.

## Réencodage des vidéos

Le but : le plus petit fichier possible à qualité visuellement égale, lisible partout (télés, Plex, téléphones,
ordinateurs, VLC). Le script `ffmpeg` proposé est construit vidéo par vidéo d'après `ffprobe`
(`src/suggest/video.rs`) :

| Point              | Réglage                                                                                   |
|--------------------|-------------------------------------------------------------------------------------------|
| Codec              | HEVC (x265) : ~40 % de moins que H.264 à qualité égale, décodé par le matériel des télés depuis 2016, des iPhone, des Android et des ordinateurs récents. L'AV1, plus compact, reste mal lu par les appareils de moins de 3 ou 4 ans. |
| Profil             | toujours 4:2:0 : Main (8 bits) pour une source 8 bits, Main 10 pour une source 10 bits ou HDR. Une source 4:2:2 (caméra, ProRes) donnerait sinon un profil « Rext » qu'aucune télé ne lit. |
| Qualité            | ≤ 720p : CRF 22, preset `slow` ; 1080p : CRF 23, `slow` ; 1440p et 4K : CRF 24, `medium` (le `slow` prendrait des heures par film). Plus l'image est petite, plus la télé l'agrandit et montre ses défauts. |
| Débit maximal      | 6, 12 et 30 Mb/s (VBV) selon ces trois tranches, pour rester dans ce que décodent les téléphones et ce que Plex diffuse sans transcoder. |
| HDR                | HDR10 et HLG conservés (couleurs BT.2020, métadonnées de luminance vérifiées) ; le Dolby Vision ne survit pas à un réencodage : ces vidéos ne sont pas proposées. |
| Entrelacé          | désentrelacé (`bwdif`, une image par trame : 50i → 50p), sinon effet de peigne sur les écrans modernes. |
| Son                | AAC, AC-3, E-AC-3 et MP3 copiés tels quels ; les autres en AAC 192 kb/s (stéréo) ou AAC 5.1 384 kb/s (DTS, TrueHD, PCM, FLAC… ; 7.1 ramené en 5.1). |
| Sous-titres        | conservés : texte → `mov_text` dans le MP4 ; image (PGS, DVD) → fichier `.mkv`, le MP4 ne les accepte pas. |
| Conteneur          | MP4 avec l'étiquette `hvc1` (indispensable aux appareils Apple) et `+faststart` (lecture immédiate en streaming) ; MKV seulement pour les sous-titres image. |

Sans `ffprobe` au moment de l'analyse, le script garde tout tel quel dans un `.mkv` en Main 10 et CRF 23.
L'original n'est jamais touché : le fichier réencodé s'écrit à côté (`.hevc.mp4`), sans écraser un fichier
existant.

## Optimisation automatique par lots

« Optimiser automatiquement… » dans la carte des vidéos (`src/transcode.rs`) traite les vidéos cochées une à
une, sur cet ordinateur, même quand elles sont sur un NAS :

1. encodage dans un dossier temporaire local (`relief-videos` du dossier temporaire du système), avec les
   réglages ci-dessus, en logiciel (x265) ou, en option, avec la puce graphique (VideoToolbox sur Mac, NVENC ou
   Quick Sync ailleurs ; 10 à 20 fois plus rapide, fichiers 20 à 40 % plus gros) ;
2. vérification : codec HEVC, même durée (± 1 s ou 0,5 %), autant de pistes audio et de sous-titres, et au moins
   10 % plus petit ; sinon le résultat est jeté et l'original reste en place ;
3. copie à côté de l'original sous un nom caché (`.<nom>.relief-part`), déplacement de l'original dans
   `Originaux remplacés (Relief)` à la racine du dossier analysé (même arborescence, avec un `.plexignore`
   pour que Plex ne l'indexe pas), puis la copie prend le nom de l'original en `.mp4` : Plex retrouve le même
   épisode. Si une étape échoue, l'original revient à sa place ;
4. au bout de 30 jours, une carte des Suggestions propose de vider ce dossier, avec confirmation : la
   suppression est définitive (un partage réseau n'a pas de corbeille).

L'ordinateur reste éveillé pendant l'encodage (`caffeinate` sur Mac). La file est enregistrée après chaque
vidéo : arrêtée, ou interrompue par la fermeture de Relief, elle est proposée à la reprise au lancement suivant.

Les doublons sont détectés par empreinte partielle, rapide mais pas infaillible : une empreinte complète
(BLAKE3) avant suppression est prévue dans le TODO.
