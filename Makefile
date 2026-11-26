# Strata — tâches courantes. `make help` pour la liste.

# rustup installé par Homebrew est « keg-only » : ni cargo ni rustc ne sont dans le PATH du shell.
# On ajoute ses dossiers au PATH des commandes lancées, et on désigne cargo par son chemin absolu :
# le make 3.81 de macOS cherche la commande dans le PATH d'origine, pas dans celui exporté ici.
RUST_BIN := $(HOME)/.cargo/bin /opt/homebrew/opt/rustup/bin /usr/local/opt/rustup/bin
empty :=
space := $(empty) $(empty)
export PATH := $(subst $(space),:,$(RUST_BIN)):$(PATH)

CARGO   ?= $(firstword $(wildcard $(addsuffix /cargo,$(RUST_BIN))) cargo)
APP     := Strata
VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TARGET  ?=
DIR     ?=
DIST    := dist

ifeq ($(OS),Windows_NT)
  EXE := .exe
else
  EXE :=
endif

.DEFAULT_GOAL := help
.PHONY: help build release run run-release check lint fmt fmt-check test clean dist \
        universal-macos app-macos dmg notarize appimage icons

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
DMG := $(DIST)/Strata-$(VERSION)-macos-$(MAC_ARCH).dmg

# Signature macOS : « - » (ad hoc) par défaut ; une identité « Developer ID Application: … » active le
# runtime renforcé et l'horodatage, exigés par la notarisation.
SIGN_IDENTITY ?= -
ifeq ($(SIGN_IDENTITY),-)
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

run: ## Lance l'application (DIR=dossier pour analyser directement)
	$(CARGO) run -- $(DIR)

run-release: release ## Lance la version optimisée
	./target/release/$(APP)$(EXE) $(DIR)

check: fmt-check lint test ## Formatage, clippy et tests (à lancer avant chaque commit)

lint: ## Clippy, avertissements bloquants
	$(CARGO) clippy --all-targets -- -D warnings

fmt: ## Formate le code
	$(CARGO) fmt

fmt-check: ## Vérifie le formatage sans modifier
	$(CARGO) fmt --check

test: ## Tests unitaires
	$(CARGO) test

clean: ## Supprime les artefacts de compilation (target/ et dist/)
	$(CARGO) clean
	rm -rf $(DIST)

dist: release ## Binaire optimisé dans dist/ (archive .tar.gz ou .zip)
	@mkdir -p $(DIST)
	@BIN=target/$(if $(TARGET),$(TARGET)/)release/$(APP)$(EXE); \
	NAME=$(APP)-$(VERSION)-$(if $(TARGET),$(TARGET),$$(rustc -vV | sed -n 's/host: //p')); \
	mkdir -p $(DIST)/$$NAME && cp $$BIN README.md LICENSE-MIT LICENSE-APACHE $(DIST)/$$NAME/ && \
	if [ "$(EXE)" = ".exe" ]; then (cd $(DIST) && zip -qr $$NAME.zip $$NAME); \
	else tar -C $(DIST) -czf $(DIST)/$$NAME.tar.gz $$NAME; fi && \
	echo "→ $(DIST)/$$NAME"

universal-macos: ## Binaire macOS universel (Apple Silicon + Intel)
	@for t in $(MACOS_TARGETS); do $(CARGO) build --release --target $$t || exit 1; done
	@mkdir -p target/universal-apple-darwin/release
	lipo -create -output $(MAC_BIN) $(foreach t,$(MACOS_TARGETS),target/$(t)/release/$(APP))
	@lipo -info $(MAC_BIN)

# Sans identité (SIGN_IDENTITY=-), signature ad hoc : le paquet reste cohérent pour Gatekeeper sur Apple Silicon.
app-macos: $(MAC_DEP) ## Paquet dist/Strata.app (UNIVERSAL=1 pour Apple Silicon + Intel)
	@rm -rf $(DIST)/Strata.app && mkdir -p $(DIST)/Strata.app/Contents/MacOS
	@mkdir -p $(DIST)/Strata.app/Contents/Resources
	cp $(MAC_BIN) $(DIST)/Strata.app/Contents/MacOS/$(APP)
	sed 's/@VERSION@/$(VERSION)/g' packaging/macos/Info.plist > $(DIST)/Strata.app/Contents/Info.plist
	@rm -rf $(DIST)/Strata.iconset && $(MAC_BIN) --export-iconset $(DIST)/Strata.iconset
	iconutil -c icns -o $(DIST)/Strata.app/Contents/Resources/Strata.icns $(DIST)/Strata.iconset
	@rm -rf $(DIST)/Strata.iconset
	codesign --force --sign "$(SIGN_IDENTITY)" $(SIGN_FLAGS) $(DIST)/Strata.app
	@echo "→ $(DIST)/Strata.app (glisse-le dans /Applications)"

dmg: app-macos ## Image disque dist/Strata-<version>-macos-<arch>.dmg
	@rm -rf $(DIST)/dmg $(DMG) && mkdir -p $(DIST)/dmg
	cp -R $(DIST)/Strata.app $(DIST)/dmg/
	ln -s /Applications $(DIST)/dmg/Applications
	hdiutil create -volname "Strata $(VERSION)" -srcfolder $(DIST)/dmg -fs HFS+ -format UDZO -ov $(DMG)
	@rm -rf $(DIST)/dmg
	@if [ "$(SIGN_IDENTITY)" != "-" ]; then codesign --force --sign "$(SIGN_IDENTITY)" --timestamp $(DMG); fi
	cd $(DIST) && shasum -a 256 $(notdir $(DMG)) > $(notdir $(DMG)).sha256
	@echo "→ $(DMG)"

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
APPIMAGE := $(DIST)/Strata-$(VERSION)-linux-$(shell uname -m).AppImage
appimage: release ## Linux : dist/Strata-<version>-linux-<arch>.AppImage (appimagetool requis)
	@rm -rf $(DIST)/AppDir && mkdir -p $(DIST)/AppDir/usr/bin
	cp target/$(if $(TARGET),$(TARGET)/)release/$(APP) $(DIST)/AppDir/usr/bin/
	cp packaging/linux/strata.desktop packaging/linux/strata.png $(DIST)/AppDir/
	ln -s usr/bin/$(APP) $(DIST)/AppDir/AppRun
	ARCH=$(shell uname -m) appimagetool $(DIST)/AppDir $(APPIMAGE)
	@rm -rf $(DIST)/AppDir
	cd $(DIST) && sha256sum $(notdir $(APPIMAGE)) > $(notdir $(APPIMAGE)).sha256
	@echo "→ $(APPIMAGE)"

icons: build ## Régénère l'icône Windows (.ico) et l'icône Linux depuis l'icône dessinée
	@rm -rf $(DIST)/icons && ./target/debug/$(APP)$(EXE) --export-iconset $(DIST)/icons
	python3 scripts/make_ico.py $(DIST)/icons packaging/windows/Strata.ico
	cp $(DIST)/icons/icon_256x256.png packaging/linux/strata.png
	@rm -rf $(DIST)/icons
