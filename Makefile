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
        universal-macos app-macos dmg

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
	mkdir -p $(DIST)/$$NAME && cp $$BIN README.md $(DIST)/$$NAME/ && \
	if [ "$(EXE)" = ".exe" ]; then (cd $(DIST) && zip -qr $$NAME.zip $$NAME); \
	else tar -C $(DIST) -czf $(DIST)/$$NAME.tar.gz $$NAME; fi && \
	echo "→ $(DIST)/$$NAME"

universal-macos: ## Binaire macOS universel (Apple Silicon + Intel)
	@for t in $(MACOS_TARGETS); do $(CARGO) build --release --target $$t || exit 1; done
	@mkdir -p target/universal-apple-darwin/release
	lipo -create -output $(MAC_BIN) $(foreach t,$(MACOS_TARGETS),target/$(t)/release/$(APP))
	@lipo -info $(MAC_BIN)

# Signature ad hoc (sans identité Apple) : le paquet reste cohérent pour Gatekeeper sur Apple Silicon.
app-macos: $(MAC_DEP) ## Paquet dist/Strata.app (UNIVERSAL=1 pour Apple Silicon + Intel)
	@rm -rf $(DIST)/Strata.app && mkdir -p $(DIST)/Strata.app/Contents/MacOS
	@mkdir -p $(DIST)/Strata.app/Contents/Resources
	cp $(MAC_BIN) $(DIST)/Strata.app/Contents/MacOS/$(APP)
	sed 's/@VERSION@/$(VERSION)/g' packaging/macos/Info.plist > $(DIST)/Strata.app/Contents/Info.plist
	@rm -rf $(DIST)/Strata.iconset && $(MAC_BIN) --export-iconset $(DIST)/Strata.iconset
	iconutil -c icns -o $(DIST)/Strata.app/Contents/Resources/Strata.icns $(DIST)/Strata.iconset
	@rm -rf $(DIST)/Strata.iconset
	codesign --force --deep --sign - $(DIST)/Strata.app
	@echo "→ $(DIST)/Strata.app (glisse-le dans /Applications)"

dmg: app-macos ## Image disque dist/Strata-<version>-macos-<arch>.dmg
	@rm -rf $(DIST)/dmg $(DMG) && mkdir -p $(DIST)/dmg
	cp -R $(DIST)/Strata.app $(DIST)/dmg/
	ln -s /Applications $(DIST)/dmg/Applications
	hdiutil create -volname "Strata $(VERSION)" -srcfolder $(DIST)/dmg -fs HFS+ -format UDZO -ov $(DMG)
	@rm -rf $(DIST)/dmg
	cd $(DIST) && shasum -a 256 $(notdir $(DMG)) > $(notdir $(DMG)).sha256
	@echo "→ $(DMG)"
