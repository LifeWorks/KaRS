#!/bin/sh
# Render icon.svg to the PNGs kept next to it (run after changing it):
# icon-256.png (the window icon, embedded in the app, and the .desktop /
# AppImage icon), icon-512.png (the macOS .icns is made from it by
# package.sh). With rsvg-convert (librsvg), else ImageMagick's convert.
set -eu
cd "$(dirname "$0")"
for s in 256 512; do
  if command -v rsvg-convert > /dev/null; then
    rsvg-convert -w "$s" -h "$s" icon.svg -o "icon-$s.png"
  else
    convert -background none -density $((s * 288 / 512)) icon.svg -resize "${s}x${s}" "PNG32:icon-$s.png"
  fi
done
