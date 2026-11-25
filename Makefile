# Strata — tâches courantes. `make help` pour la liste.

# rustup installé par Homebrew est « keg-only » : on l'ajoute au PATH.
export PATH := $(HOME)/.cargo/bin:/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin:$(PATH)

CARGO   ?= cargo
APP     := strata
VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TARGET  ?=
DIR     ?= $(HOME)
DIST    := dist

ifeq ($(OS),Windows_NT)
  EXE := .exe
else
  EXE :=
endif

.DEFAULT_GOAL := help
.PHONY: help build release run run-release check lint fmt fmt-check test clean dist app-macos

help: ## Affiche cette aide
	@awk 'BEGIN {FS = ":.*##"} /^[a-zA-Z_-]+:.*##/ {printf "  \033[36m%-12s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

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

app-macos: release ## Paquet Strata.app pour macOS dans dist/
	@rm -rf $(DIST)/Strata.app && mkdir -p $(DIST)/Strata.app/Contents/MacOS
	cp target/release/$(APP) $(DIST)/Strata.app/Contents/MacOS/$(APP)
	sed 's/@VERSION@/$(VERSION)/g' packaging/macos/Info.plist > $(DIST)/Strata.app/Contents/Info.plist
	@echo "→ $(DIST)/Strata.app (glisse-le dans /Applications)"
