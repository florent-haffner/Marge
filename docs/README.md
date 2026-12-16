# Marge documentation

The [README](../README.md) introduces Marge, how to install it and how to use it. These pages go further:

| Page                                       | For             | Contents                                                              |
|--------------------------------------------|-----------------|-----------------------------------------------------------------------|
| [Safeguards](safeguards.md)                | users           | what Marge will never touch, and how that is guaranteed              |
| [Measurements and suggestions](measurements.md) | users      | how sizes are counted, where suggestions come from                    |
| [Privacy](privacy.md)                      | users           | what leaves the machine (almost nothing)                              |
| [Architecture](architecture.md)            | contributors    | library and interface, modules, data flow, code rules                 |
| [Development](development.md)              | contributors    | building, testing, the repository's Git rules                         |
| [Distribution](distribution.md)            | maintainers     | publishing a version, CI, macOS signing, Linux and Windows packages   |

The README screenshots live in [`screenshots/`](screenshots). They show a reproducible demo folder (sparse
files: ~104 GB counted, ~20 MB on disk) with the French interface; the overview and cleanup dialog show the
machine's own disk and caches; the local AI models are an example list (`--demo-models`), cropped to their
card. To regenerate them after `make release`:

```sh
python3 scripts/make_demo.py target/demo
for t in light dark; do
  for v in overview explorer files suggestions; do
    target/release/Marge "$PWD/target/demo" --view $v --theme $t --lang fr --no-update-check \
      --screenshot docs/screenshots/$v-$t.png
  done
  target/release/Marge "$PWD/target/demo" --view overview --ask-clean --theme $t --lang fr --no-update-check \
    --screenshot docs/screenshots/cleanup-$t.png
  target/release/Marge --view overview --demo-models --theme $t --lang fr --no-update-check \
    --screenshot /tmp/models-$t.png
  sips --cropToHeightWidth 650 1100 --cropOffset 168 248 /tmp/models-$t.png \
    --out docs/screenshots/models-$t.png
done
```

`--screenshot` waits until the scan, the suggestions and the cleanable caches are measured, then saves the
window and quits; `--ask-clean` opens the one-click cleanup dialog; `--demo-models` shows example models and
scrolls the overview to their card.

The roadmap is in [TODO.md](../TODO.md).
