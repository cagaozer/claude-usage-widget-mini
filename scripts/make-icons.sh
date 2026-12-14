#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Render every platform icon from assets/images/icon.svg.
# Usage: scripts/make-icons.sh   (needs resvg: cargo install resvg; and Python Pillow)
set -euo pipefail
cd "$(dirname "$0")/.."

command -v resvg >/dev/null || { echo "resvg not found: run 'cargo install resvg'" >&2; exit 1; }
python3 -I -c "import PIL" 2>/dev/null || { echo "Pillow not found: run 'pip install pillow'" >&2; exit 1; }

svg=assets/images/icon.svg
render() { resvg -w "$1" -h "$1" "$svg" "$2"; }

# Linux: hicolor sizes plus the scalable SVG.
mkdir -p packaging/linux/icons
for n in 16 24 32 48 64 128 256; do
  render "$n" "packaging/linux/icons/claude-usage-widget-$n.png"
done
cp "$svg" packaging/linux/icons/claude-usage-widget.svg

# macOS iconset (icon_SxS@2x.png is 2S px).
set_dir=macos/assets/AppIcon.iconset
mkdir -p "$set_dir"
for s in 16 32 128 256 512; do
  render "$s" "$set_dir/icon_${s}x${s}.png"
  render "$((s * 2))" "$set_dir/icon_${s}x${s}@2x.png"
done

# Windows ico, from direct renders at each size.
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
sizes=(16 20 24 32 40 48 64 256)
for n in "${sizes[@]}"; do render "$n" "$tmp/$n.png"; done
python3 -I -c '
import sys
from PIL import Image
tmp, out, sizes = sys.argv[1], sys.argv[2], [int(s) for s in sys.argv[3:]]
imgs = [Image.open(f"{tmp}/{n}.png").convert("RGBA") for n in sizes]
imgs[-1].save(out, format="ICO", sizes=[(n, n) for n in sizes], append_images=imgs[:-1])
' "$tmp" windows/assets/icon.ico "${sizes[@]}"
echo "icons written"
