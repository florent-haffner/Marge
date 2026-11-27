#!/usr/bin/env python3
"""Build the macOS application icon from the two drawn styles.

    python3 scripts/make_app_icon.py RELIEF_BINARY RESOURCES_DIR

Exports the light and dark iconsets with `Relief --export-iconset[-dark]`, then:
- with Xcode's `actool`: an asset catalog (`Assets.car`, light and dark
  appearances, so the Dock follows the system theme) plus `Relief.icns`;
- without it: `Relief.icns` (light only) through `iconutil`.

Info.plist names both (`CFBundleIconName` = AppIcon, `CFBundleIconFile` =
Relief): macOS uses the catalog when present, the .icns otherwise.
"""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

binary, resources = Path(sys.argv[1]), Path(sys.argv[2])
resources.mkdir(parents=True, exist_ok=True)

with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    light, dark = tmp / "light.iconset", tmp / "dark.iconset"
    subprocess.run([binary, "--export-iconset", light], check=True)
    subprocess.run([binary, "--export-iconset-dark", dark], check=True)

    actool = subprocess.run(["xcrun", "--find", "actool"], capture_output=True, text=True)
    if actool.returncode == 0:
        icon_set = tmp / "Assets.xcassets" / "AppIcon.appiconset"
        icon_set.mkdir(parents=True)
        info = {"version": 1, "author": "xcode"}
        (icon_set.parent / "Contents.json").write_text(json.dumps({"info": info}))
        images = []
        for png in sorted(light.glob("*.png")):
            # icon_16x16.png, icon_16x16@2x.png
            size = png.stem.split("_")[1].split("@")[0]
            scale = "2x" if "@2x" in png.stem else "1x"
            for style, folder in (("light", light), ("dark", dark)):
                name = f"{style}_{png.name}"
                shutil.copy(folder / png.name, icon_set / name)
                entry = {"idiom": "mac", "size": size, "scale": scale, "filename": name}
                if style == "dark":
                    entry["appearances"] = [{"appearance": "luminosity", "value": "dark"}]
                images.append(entry)
        (icon_set / "Contents.json").write_text(json.dumps({"images": images, "info": info}))
        out = tmp / "out"
        out.mkdir()
        subprocess.run(
            [
                "xcrun", "actool", tmp / "Assets.xcassets", "--compile", out,
                "--platform", "macosx", "--minimum-deployment-target", "11.0",
                "--app-icon", "AppIcon", "--output-partial-info-plist", out / "partial.plist",
            ],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        shutil.copy(out / "Assets.car", resources / "Assets.car")
        shutil.copy(out / "AppIcon.icns", resources / "Relief.icns")
        print("icône claire et sombre (Assets.car)")
    else:
        subprocess.run(["iconutil", "-c", "icns", "-o", resources / "Relief.icns", light], check=True)
        print("icône claire seulement (actool introuvable)")
