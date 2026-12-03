# Marge — tâches courantes. `make help` pour la liste.

# rustup installé par Homebrew est « keg-only » : ni cargo ni rustc ne sont dans le PATH du shell.
# On ajoute ses dossiers au PATH des commandes lancées, et on désigne cargo par son chemin absolu :
# le make 3.81 de macOS cherche la commande dans le PATH d'origine, pas dans celui exporté ici.
RUST_BIN := $(HOME)/.cargo/bin /opt/homebrew/opt/rustup/bin /usr/local/opt/rustup/bin
empty :=
space := $(empty) $(empty)
export PATH := $(subst $(space),:,$(RUST_BIN)):$(PATH)

CARGO   ?= $(firstword $(wildcard $(addsuffix /cargo,$(RUST_BIN))) cargo)
APP     := Marge
VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TARGET  ?=
DIR     ?=
DIST    := dist

ifeq ($(OS),Windows_NT)
  EXE := .exe
else
  EXE :=
endif

# Dernière ligne des tâches qui compilent : target/ est supprimé quand la tâche demandée (la dernière) a réussi.
# KEEP_TARGET=1 pour enchaîner des compilations ; `build` et `release` gardent target/, où est leur résultat.
CLEAN = $(if $(filter $@,$(lastword $(MAKECMDGOALS))),@scripts/clean_target.sh)
# `make run` finit souvent par Ctrl-C, qui ne doit pas empêcher la suppression.
RUN_THEN_CLEAN = trap : INT; $(1); s=$$?; scripts/clean_target.sh; exit $$s

.DEFAULT_GOAL := help
.PHONY: help build release run run-release install licenses check lint fmt fmt-check test clean dist \
        universal-macos app-macos dmg notarize appimage icons dev-certificate

# macOS : UNIVERSAL=1 produit un binaire Apple Silicon + Intel (lipo).
MACOS_TARGETS := aarch64-apple-darwin x86_64-apple-darwin
ifeq ($(UNIVERSAL),1)
  MAC_BIN  := target/universal-apple-darwin/release/$(APP)
  MAC_DEP  := universal-macos
  MAC_ARCH := universal
else
  MAC_BIN  := target/$(if $(TARGET),$(TARGET)/)release/$(APP)
  MAC_DEP  := release
  MAC_ARCH := $(shell uname -m)
endif
DMG := $(DIST)/Marge-$(VERSION)-macos-$(MAC_ARCH).dmg

# Signature macOS : « - » (ad hoc) par défaut ; une identité « Developer ID Application: … » active le
# runtime renforcé et l'horodatage, exigés par la notarisation.
# `make install` et `make run` prennent le certificat local s'il existe (`make dev-certificate`) : signature
# stable, donc autorisations gardées d'une compilation à l'autre. Jamais pour une image disque.
# Le certificat créé sous l'ancien nom (« Relief Local Dev ») sert encore tant qu'il n'y a pas le nouveau.
DEV_IDENTITY := Marge Local Dev
ifneq ($(filter install run run-release,$(MAKECMDGOALS)),)
  ifeq ($(shell uname),Darwin)
    ifeq ($(shell security find-certificate -c "$(DEV_IDENTITY)" 2>/dev/null),)
      ifneq ($(shell security find-certificate -c "Relief Local Dev" 2>/dev/null),)
        DEV_IDENTITY := Relief Local Dev
      endif
    endif
    ifneq ($(shell security find-certificate -c "$(DEV_IDENTITY)" 2>/dev/null),)
      SIGN_IDENTITY ?= $(DEV_IDENTITY)
    endif
  endif
endif
SIGN_IDENTITY ?= -
ifeq ($(SIGN_IDENTITY),-)
  SIGN_FLAGS :=
else ifeq ($(SIGN_IDENTITY),$(DEV_IDENTITY))
  SIGN_FLAGS :=
else
  SIGN_FLAGS := --options runtime --timestamp
endif

help: ## Affiche cette aide
	@awk 'BEGIN {FS = ":.*##"} /^[a-zA-Z_-]+:.*##/ {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

build: ## Compile en mode debug
	$(CARGO) build

release: ## Compile en mode optimisé (TARGET=triplet pour une autre cible)
	$(CARGO) build --release $(if $(TARGET),--target $(TARGET))

# macOS et Linux : la version compilée prend la place de l'application installée (même dossier, même
# identifiant), l'ancienne est quittée d'abord ; le Dock ou le lanceur garde une seule icône, à sa place.
UNAME := $(shell uname)
ifeq ($(UNAME),Darwin)
run: build ## Remplace l'app installée par cette version (une seule icône) et la lance ici (DIR=dossier)
	@$(call bundle,target/debug/$(APP),target/debug/Marge.app)
	@$(call RUN_THEN_CLEAN,scripts/install_app.sh target/debug/Marge.app --foreground $(DIR))

run-release: release ## Pareil, en version optimisée
	@$(call bundle,target/release/$(APP),target/release/Marge.app)
	@$(call RUN_THEN_CLEAN,scripts/install_app.sh target/release/Marge.app --foreground $(DIR))

install: app-macos ## Installe la version optimisée à la place de l'app installée, puis l'ouvre
	@scripts/install_app.sh $(DIST)/Marge.app
	$(CLEAN)
else ifeq ($(OS),Windows_NT)
run:
	$(CARGO) run -- $(DIR)

run-release: release
	./target/release/$(APP)$(EXE) $(DIR)
else
run: build
	@$(call RUN_THEN_CLEAN,scripts/install_app.sh target/debug/$(APP) --foreground $(DIR))

run-release: release
	@$(call RUN_THEN_CLEAN,scripts/install_app.sh target/release/$(APP) --foreground $(DIR))

install: release
	@scripts/install_app.sh target/release/$(APP)
	$(CLEAN)
endif

check: fmt-check lint test ## Formatage, clippy et tests (à lancer avant chaque commit)
	$(CLEAN)

lint: ## Clippy, avertissements bloquants
	$(CARGO) clippy --all-targets -- -D warnings
	$(CLEAN)

fmt: ## Formate le code
	$(CARGO) fmt

fmt-check: ## Vérifie le formatage sans modifier
	$(CARGO) fmt --check

test: ## Tests unitaires
	$(CARGO) test
	$(CLEAN)

clean-target: ## Supprime target/ si aucune compilation n'est en cours
	@scripts/clean_target.sh

clean: ## Supprime les artefacts de compilation (target/ et dist/)
	$(CARGO) clean
	rm -rf $(DIST)

dist: release ## Binaire optimisé dans dist/ (archive .tar.gz ou .zip)
	@mkdir -p $(DIST)
	@BIN=target/$(if $(TARGET),$(TARGET)/)release/$(APP)$(EXE); \
	NAME=$(APP)-$(VERSION)-$(if $(TARGET),$(TARGET),$$(rustc -vV | sed -n 's/host: //p')); \
	mkdir -p $(DIST)/$$NAME && cp $$BIN README.md LICENSE-MIT LICENSE-APACHE THIRD_PARTY_LICENSES.html $(DIST)/$$NAME/ && \
	if [ "$(EXE)" = ".exe" ]; then (cd $(DIST) && zip -qr $$NAME.zip $$NAME); \
	else tar -C $(DIST) -czf $(DIST)/$$NAME.tar.gz $$NAME; fi && \
	echo "→ $(DIST)/$$NAME"
	$(CLEAN)

universal-macos: ## Binaire macOS universel (Apple Silicon + Intel)
	@for t in $(MACOS_TARGETS); do $(CARGO) build --release --target $$t || exit 1; done
	@mkdir -p target/universal-apple-darwin/release
	lipo -create -output $(MAC_BIN) $(foreach t,$(MACOS_TARGETS),target/$(t)/release/$(APP))
	@lipo -info $(MAC_BIN)

# Paquet .app : $(1) binaire, $(2) dossier du paquet. Icône claire et sombre (scripts/make_app_icon.py).
# Sans identité (SIGN_IDENTITY=-), signature ad hoc : le paquet reste cohérent pour Gatekeeper sur Apple Silicon.
define bundle
	rm -rf $(2) && mkdir -p $(2)/Contents/MacOS $(2)/Contents/Resources && \
	cp $(1) $(2)/Contents/MacOS/$(APP) && \
	cp THIRD_PARTY_LICENSES.html $(2)/Contents/Resources/ && \
	sed 's/@VERSION@/$(VERSION)/g' packaging/macos/Info.plist > $(2)/Contents/Info.plist && \
	python3 scripts/make_app_icon.py $(1) $(2)/Contents/Resources && \
	codesign --force --sign "$(SIGN_IDENTITY)" $(SIGN_FLAGS) $(2)
endef

app-macos: $(MAC_DEP) ## Paquet dist/Marge.app (UNIVERSAL=1 pour Apple Silicon + Intel)
	@mkdir -p $(DIST)
	$(call bundle,$(MAC_BIN),$(DIST)/Marge.app)
	@echo "→ $(DIST)/Marge.app (make install le met à la place de /Applications/Marge.app)"
	$(CLEAN)

dmg: app-macos ## Image disque dist/Marge-<version>-macos-<arch>.dmg
	@rm -rf $(DIST)/dmg $(DMG) && mkdir -p $(DIST)/dmg
	cp -R $(DIST)/Marge.app $(DIST)/dmg/
	ln -s /Applications $(DIST)/dmg/Applications
	hdiutil create -volname "Marge $(VERSION)" -srcfolder $(DIST)/dmg -fs HFS+ -format UDZO -ov $(DMG)
	@rm -rf $(DIST)/dmg
	@if [ "$(SIGN_IDENTITY)" != "-" ]; then codesign --force --sign "$(SIGN_IDENTITY)" --timestamp $(DMG); fi
	cd $(DIST) && shasum -a 256 $(notdir $(DMG)) > $(notdir $(DMG)).sha256
	@# The bundle now lives in the disk image: no second Marge left around.
	@rm -rf $(DIST)/Marge.app
	@echo "→ $(DMG)"
	$(CLEAN)

# Fichiers macOS d'une release (TAG=v0.1.0, sinon la version de Cargo.toml), depuis les sources du tag.
.PHONY: release-macos clean-target
release-macos: ## macOS : construit le .dmg d'un tag, l'envoie et publie la release avec UPLOAD=1
	scripts/release_macos.sh $(TAG) $(if $(UPLOAD),--upload)

# Clé API App Store Connect : NOTARY_KEY (fichier .p8), NOTARY_KEY_ID, NOTARY_ISSUER.
notarize: ## Notarise et agrafe l'image disque signée (SIGN_IDENTITY et NOTARY_* requis)
	@test "$(SIGN_IDENTITY)" != "-" || { echo "SIGN_IDENTITY requis (Developer ID Application)"; exit 1; }
	@test -n "$(NOTARY_KEY)" -a -n "$(NOTARY_KEY_ID)" -a -n "$(NOTARY_ISSUER)" || \
		{ echo "NOTARY_KEY, NOTARY_KEY_ID et NOTARY_ISSUER requis"; exit 1; }
	xcrun notarytool submit $(DMG) --key "$(NOTARY_KEY)" --key-id "$(NOTARY_KEY_ID)" \
		--issuer "$(NOTARY_ISSUER)" --wait
	xcrun stapler staple $(DMG)
	cd $(DIST) && shasum -a 256 $(notdir $(DMG)) > $(notdir $(DMG)).sha256

# Linux : AppImage autonome, sauf GTK 3 et la glibc, pris sur le système. Il faut appimagetool dans le PATH.
APPIMAGE := $(DIST)/Marge-$(VERSION)-linux-$(shell uname -m).AppImage
appimage: release ## Linux : dist/Marge-<version>-linux-<arch>.AppImage (appimagetool requis)
	@rm -rf $(DIST)/AppDir && mkdir -p $(DIST)/AppDir/usr/bin
	cp target/$(if $(TARGET),$(TARGET)/)release/$(APP) $(DIST)/AppDir/usr/bin/
	cp packaging/linux/marge.desktop packaging/linux/marge.png THIRD_PARTY_LICENSES.html $(DIST)/AppDir/
	ln -s usr/bin/$(APP) $(DIST)/AppDir/AppRun
	ARCH=$(shell uname -m) appimagetool $(DIST)/AppDir $(APPIMAGE)
	@rm -rf $(DIST)/AppDir
	cd $(DIST) && sha256sum $(notdir $(APPIMAGE)) > $(notdir $(APPIMAGE)).sha256
	$(CLEAN)
	@echo "→ $(APPIMAGE)"

# Avis de licence des dépendances (cargo install cargo-about --features cli) : à régénérer quand Cargo.lock change ;
# la CI vérifie qu'il est à jour. Joint à tous les paquets et embarqué dans l'exécutable (« À propos »).
licenses: ## Régénère THIRD_PARTY_LICENSES.html (cargo about)
	$(CARGO) about generate --fail about.hbs -o THIRD_PARTY_LICENSES.html

dev-certificate: ## macOS : certificat local, pour garder les autorisations d'une compilation à l'autre
	@scripts/dev_certificate.sh "$(DEV_IDENTITY)"

icons: build ## Régénère l'icône Windows (.ico) et l'icône Linux depuis l'icône dessinée
	@rm -rf $(DIST)/icons && ./target/debug/$(APP)$(EXE) --export-iconset $(DIST)/icons
	python3 scripts/make_ico.py $(DIST)/icons packaging/windows/Marge.ico
	cp $(DIST)/icons/icon_256x256.png packaging/linux/marge.png
	@rm -rf $(DIST)/icons
	$(CLEAN)
