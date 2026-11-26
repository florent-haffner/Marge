#!/usr/bin/env python3
"""Build a fake 'demo' folder for the README screenshots (docs/screenshots).

Big files are fully sparse (no allocated block), so Strata counts their
apparent size (~104 GB) while they take ~20 MB on disk. A few small files hold
real content so the duplicate finder has something to show.

    python3 scripts/make_demo.py [FOLDER]   # default: target/demo

Keep FOLDER out of system paths such as /tmp: safety.rs protects them and no
suggestion would show.
"""
import os
import random
import shutil
import sys
import time

root = sys.argv[1] if len(sys.argv) > 1 else "target/demo"
shutil.rmtree(root, ignore_errors=True)
random.seed(7)
NOW = time.time()
DAY = 86400
GB, MB, KB = 1 << 30, 1 << 20, 1 << 10


def sparse(rel, size, days):
    p = os.path.join(root, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "wb") as f:
        f.truncate(int(size))
    t = NOW - days * DAY
    os.utime(p, (t, t))


def real(rel, data, days):
    p = os.path.join(root, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "wb") as f:
        f.write(data)
    t = NOW - days * DAY
    os.utime(p, (t, t))


def rnd_days(lo, hi):
    return random.uniform(lo, hi)


# Videos
sparse("Vidéos/camescope_1998.avi", 4.1 * GB, 5440)
sparse("Vidéos/mariage_2016.mov", 9.3 * GB, 2900)
sparse("Vidéos/vacances_bretagne.mov", 6.3 * GB, 2100)
sparse("Vidéos/conference_2019.mp4", 3.6 * GB, 1900)
sparse("Vidéos/drone/falaises.mp4", 2.4 * GB, 1500)
sparse("Vidéos/drone/lac.mp4", 2.2 * GB, 1480)
sparse("Vidéos/anniversaire.mp4", 2.2 * GB, 1300)

# Archives, installers, disk images
sparse("Archives/sauvegarde_2017.zip", 12.6 * GB, 2700)
sparse("Archives/ancien_mac.img", 7.3 * GB, 2500)
sparse("Téléchargements/ubuntu-22.04-desktop-amd64.iso", 6.2 * GB, 1200)
sparse("Téléchargements/Xcode_14.xip", 3.6 * GB, 1100)
sparse("Téléchargements/Logiciel-3.2.dmg", 640 * MB, 900)
sparse("Téléchargements/setup.exe", 210 * MB, 800)
sparse("Téléchargements/film.mkv.part", 1.4 * GB, 700)
sparse("Téléchargements/rapport.pdf.crdownload", 18 * MB, 650)

# Code & data: ML checkpoints, projects with build artefacts
for i in range(21):
    sparse(f"Projets/modele/checkpoints/epoch_{i:02}.pt", random.uniform(0.7, 1.05) * GB, rnd_days(800, 1400))
sparse("Projets/modele/data/train.csv", 1.1 * GB, 900)
sparse("Projets/modele/logs/entrainement.log", 420 * MB, 880)
real("Projets/site/package.json", b'{"name":"site"}\n', 1000)
for i in range(8):
    sparse(f"Projets/site/node_modules/pkg{i}/index.js", random.uniform(2, 60) * MB, rnd_days(950, 1100))
real("Projets/outil/Cargo.toml", b'[package]\nname = "outil"\n', 1000)
for i in range(6):
    sparse(f"Projets/outil/target/debug/deps/libdep{i}.rlib", random.uniform(20, 140) * MB, rnd_days(400, 1000))
sparse("Projets/outil/target/debug/deps/libdep12.rlib", 90 * MB, 420)
for i in range(4):
    sparse(f"Projets/api/.venv/lib/site-packages/mod{i}.so", random.uniform(30, 90) * MB, rnd_days(900, 1200))
real("Projets/api/pyproject.toml", b'[project]\nname = "api"\n', 1000)

# Audio
for i in range(28):
    sparse(f"Musique/album_{i // 10}/piste_{i:02}.mp3", random.uniform(6, 14) * MB, rnd_days(1500, 3500))
sparse("Musique/enregistrements/repetition.wav", 1.2 * GB, 1700)
sparse("Musique/enregistrements/concert.wav", 980 * MB, 1650)
sparse("Musique/enregistrements/maquette.aiff", 340 * MB, 1600)
sparse("Musique/enregistrements/voix.wav", 85 * MB, 1600)

# Images (with a few real duplicates)
for i in range(58):
    sparse(f"Photos/{2014 + i % 8}/IMG_{1000 + i}.jpg", random.uniform(3, 9) * MB, rnd_days(1000, 4000))
blob = random.randbytes(int(4.5 * MB))
for rel, d in [("Photos/2018/IMG_2041.jpg", 2400), ("Photos/a_trier/IMG_2041 copie.jpg", 2100),
               ("Bureau/IMG_2041.jpg", 1900)]:
    real(rel, blob, d)
sparse("Photos/scans/plan_maison.tiff", 620 * MB, 3100)
sparse("Photos/scans/carte.bmp", 48 * MB, 3000)
sparse("Photos/panorama.tif", 420 * MB, 2200)

# Documents (some real duplicates)
for i in range(58):
    sparse(f"Documents/{['factures', 'cours', 'admin'][i % 3]}/doc_{i:02}.pdf", random.uniform(0.3, 9) * MB, rnd_days(800, 3500))
doc = random.randbytes(int(2.3 * MB))
for rel, d in [("Documents/contrat_bail.pdf", 1800), ("Téléchargements/contrat_bail(1).pdf", 1700),
               ("Bureau/contrat_bail.pdf", 1650)]:
    real(rel, doc, d)
real("Documents/notes.txt", b"liste de courses\n", 1000)
real("Documents/vide.md", b"", 1000)

# Others / applications / caches
sparse("Applications/AncienneApp.app/Contents/MacOS/AncienneApp", 1.9 * GB, 2000)
sparse("Bibliothèque/Caches/navigateur/cache.db", 420 * MB, 500)
sparse("Bibliothèque/Caches/miniatures.db", 136 * MB, 520)
for i in range(11):
    sparse(f"Divers/sauvegardes/export_{i:02}.bak", random.uniform(0.1, 0.8) * GB, rnd_days(800, 1600))
sparse("Divers/machine_virtuelle.vdi", 2.9 * GB, 1400)

print("ok")
