# App icon sources ("Swap")

| File | Used for |
|---|---|
| `icon.svg` | Master, 1024×1024: 48 px and up, `.icns`, the PNGs |
| `icon-small.svg` | 24 and 32 px ICO entries and `32x32.png` (bigger glyphs, thicker strokes, darker rim) |
| `icon-16.svg` | 16 px ICO entry |
| `icon-1024.png` | Render of `icon.svg`, input to `tauri icon` |

Text in the SVGs is already converted to outlines (Inter Bold, Noto Sans CJK SC Bold), so rendering needs no fonts.

## Regenerate

Do not run `tauri icon` on its own: it overwrites the 16/24/32 px entries with plain downscales of the master. Run instead:

```sh
src-tauri/icons/source/regen.sh            # writes src-tauri/icons/*
src-tauri/icons/source/regen.sh /tmp/out   # or into another folder (this folder is not written)
```

It renders `icon-1024.png` (into this folder on a default run, into a temp folder when OUT_DIR is given), runs `tauri icon` into a temp folder, copies the desktop set
(`32x32.png 64x64.png 128x128.png 128x128@2x.png icon.png icon.icns icon.ico`), then replaces the
16/24/32 px ICO entries and `32x32.png` with native renders of `icon-16.svg` / `icon-small.svg`
(`patch_ico.py`), and lists the ICO entries (`icoinfo.py`). Expected: 16, 24, 32, 48, 64, 256.

After changing the design or fonts, rebuild the SVGs first: `REBUILD_SVG=1 src-tauri/icons/source/regen.sh`
(`build_icon.py full|small|tiny OUT.svg [--inter PATH] [--noto PATH]`).

## Prerequisites

- `rsvg-convert` (librsvg, e.g. `apt install librsvg2-bin`)
- Python 3 (standard library only for `patch_ico.py` / `icoinfo.py`)
- `npm ci` in `ui/` (provides the Tauri CLI, and Inter at `ui/node_modules/@fontsource/inter`)
- Only for `REBUILD_SVG=1`: `fontTools` (`pip install --user fonttools`) and Noto Sans CJK Bold
  (`/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc`, e.g. `apt install fonts-noto-cjk-extra`)

The output is reproducible: rerunning gives byte-identical PNGs and ICO. `icon.icns` (macOS only) has
identical chunks, but `tauri icon` writes them in a varying order, so its bytes can differ between runs.
