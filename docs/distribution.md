# Distribution

## Publier une version

1. Monter `version` dans `Cargo.toml` et committer.
2. Créer et pousser le tag correspondant : `git tag v0.2.0 && git push origin v0.2.0`.
3. Le workflow [`release.yml`](../.github/workflows/release.yml) :
   - vérifie que le tag correspond à la version et crée la release GitHub du tag ;
   - y dépose, avec leurs empreintes SHA-256 : le `.dmg` universel pour macOS, l'AppImage et le `.tar.gz` pour
     Linux (x86_64 et ARM64), le `.zip` pour Windows.

   On peut aussi le relancer à la main sur un tag existant (« Run workflow »).
4. Une fois les fichiers en ligne, remplacer l'ancienne version par la nouvelle dans les liens de la section
   « Téléchargement » du [README](../README.md) (les noms de fichiers contiennent la version).

Dès que la release est publiée, les copies de Relief déjà installées l'annoncent au lancement suivant
(voir [Confidentialité](confidentialite.md)).

Le workflow [`ci.yml`](../.github/workflows/ci.yml) lance formatage, clippy et tests sur les trois plateformes à
chaque push sur `master` et à chaque pull request.

## Paquets

| Plateforme | Cible Make            | Fichier                                         | Remarques                             |
|------------|-----------------------|-------------------------------------------------|---------------------------------------|
| macOS      | `make dmg UNIVERSAL=1`| `Relief-<version>-macos-universal.dmg`          | Apple Silicon + Intel, macOS 11+      |
| Linux      | `make appimage`       | `Relief-<version>-linux-<arch>.AppImage`        | `appimagetool` requis ; GTK 3 pris sur le système |
| Linux      | `make dist`           | `Relief-<version>-<triplet>.tar.gz`             | binaire seul                          |
| Windows    | (workflow)            | `Relief-<version>-windows-x86_64.zip`           | icône intégrée par `build.rs`         |

Les icônes Windows (`packaging/windows/Relief.ico`) et Linux (`packaging/linux/relief.png`) sont dérivées de
l'icône dessinée par l'application : `make icons` les régénère.

## Signature macOS

Sans secrets, l'application est signée ad hoc : Gatekeeper la bloque au premier lancement, et depuis
macOS 15 il faut passer par Réglages Système › Confidentialité et sécurité › Ouvrir quand même (le clic
droit › Ouvrir ne suffit plus). Pour la signer avec un compte Apple Developer (99 $/an) et la notariser, il
suffit d'ajouter ces secrets au dépôt (Settings › Secrets and variables › Actions) :

| Secret                       | Contenu                                                              |
|------------------------------|----------------------------------------------------------------------|
| `MACOS_CERTIFICATE`          | certificat « Developer ID Application » exporté en `.p12`, en base64 |
| `MACOS_CERTIFICATE_PASSWORD` | mot de passe du `.p12`                                               |
| `MACOS_SIGN_IDENTITY`        | nom de l'identité, ex. `Developer ID Application: Nom (TEAMID)`      |
| `NOTARY_KEY_P8`              | clé API App Store Connect (contenu du fichier `.p8`)                 |
| `NOTARY_KEY_ID`              | identifiant de la clé                                                |
| `NOTARY_ISSUER`              | identifiant de l'émetteur (Issuer ID)                                |

En local : `make dmg UNIVERSAL=1 SIGN_IDENTITY="Developer ID Application: …"` puis
`make notarize UNIVERSAL=1 NOTARY_KEY=clé.p8 NOTARY_KEY_ID=… NOTARY_ISSUER=…`.

## Signature Windows

Pas encore : SmartScreen avertit au premier lancement. Pistes notées dans le TODO : SignPath Foundation (gratuit
pour l'open source, sur candidature) ou Azure Trusted Signing.
