#!/usr/bin/env bash
# Package the Kappa GUI (step 15f, docs/rust-rewrite/GUI.md §14) from
# binaries already built (cargo build --release in rust/gui):
#
#   packaging/package.sh linux   BIN_DIR OUT_DIR [--appimage]
#   packaging/package.sh macos   BIN_DIR OUT_DIR
#   packaging/package.sh windows BIN_DIR OUT_DIR
#   packaging/package.sh web     DIST_DIR OUT_DIR      (web/build.sh's site)
#
# BIN_DIR holds kappa-gui and kappa-gui-server (.exe on Windows). The
# version is KAPPA_VERSION (a tag such as v4.2.0; default: the crates'
# version), the architecture ARCH (default: uname -m). Outputs, in OUT_DIR:
#
#   linux    kappa-gui-VERSION-linux-ARCH.tar.gz: the binaries, a .desktop
#            file, the icon, an install script, README, licence;
#            with --appimage also Kappa-VERSION-ARCH.AppImage (needs
#            appimagetool: APPIMAGETOOL, else appimagetool on PATH)
#   macos    kappa-gui-VERSION-macos-ARCH.zip: Kappa.app (unsigned: the
#            first start needs right click > Open, or xattr -dr
#            com.apple.quarantine Kappa.app) and kappa-gui-server
#   windows  kappa-gui-VERSION-windows-ARCH.zip: the .exe files, README,
#            licence
#   web      kappa-gui-web-VERSION.zip: the static site
#
# Each archive gets a .sha256 file. The KappaSwitchman engine of the app
# needs the Kappa tools (the kappa-tools release archive) on PATH or its
# path given in Project > Engine….
set -euo pipefail
# the packages' files readable by everyone, whatever the builder's umask
umask 022

usage() { echo "usage: $0 linux|macos|windows|web DIR OUT_DIR [--appimage]" >&2; exit 2; }
[ $# -ge 3 ] || usage
os=$1; src=$(cd "$2" && pwd); mkdir -p "$3"; out=$(cd "$3" && pwd); appimage=${4:-}
here=$(cd "$(dirname "$0")" && pwd)
gui=$(dirname "$here")
repo=$(cd "$gui/../.." && pwd)
crate_version=$(awk -F'"' '/^version = / { print $2; exit }' "$gui/Cargo.toml")
version=${KAPPA_VERSION:-$crate_version}
arch=${ARCH:-$(uname -m)}
case "$arch" in arm64) arch=aarch64 ;; AMD64 | amd64) arch=x86_64 ;; esac
work=$(mktemp -d "${TMPDIR:-/tmp}/kappa-gui-package.XXXXXX")
chmod 755 "$work"
trap 'rm -r "$work"' EXIT

# the symbols of the binaries copied (not on Windows: no symbols in the .exe)
strip_bins() {
  command -v strip > /dev/null || return 0
  case "$os" in
    linux) strip --strip-unneeded "$@" ;;
    macos) strip -x "$@" ;;
  esac
}

sha() {
  ( cd "$out" && if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi > "$1.sha256" )
  echo "$out/$1"
}

readme() {
  cat > "$1" <<EOT
Kappa GUI $version ($2)
=======================

The Kappa graphical interface (editor, simulation, plots, static analyses,
stories) written in Rust with egui. Source and documentation:
https://github.com/Kappa-Dev/KappaTools (docs/rust-rewrite/GUI.md).

  kappa-gui [MODEL.ka | URL]     the app
  kappa-gui-server [--port N]    the engine over HTTP (POST /api), for scripts
                                 and the app's "Remote server" engine

The app keeps its projects and preferences in kappa-gui/workspace.json in
the platform's configuration directory (KAPPA_GUI_CONFIG_DIR overrides).
A project's engine runs in the app by default; Project > Engine... can use a
kappa-gui-server or a KappaSwitchman process (from the kappa-tools archive,
on PATH or given by its path) instead.
EOT
}

zip_dir() { # zip_dir ARCHIVE DIR (in the current directory)
  if command -v zip > /dev/null; then zip -qr -X "$1" "$2"; else 7z a -tzip "$1" "$2" > /dev/null; fi
}

case "$os" in
linux)
  name="kappa-gui-$version-linux-$arch"
  d="$work/$name"; mkdir -p "$d"
  install -m 755 "$src/kappa-gui" "$src/kappa-gui-server" "$d/"
  strip_bins "$d/kappa-gui" "$d/kappa-gui-server"
  install -m 644 "$here/kappa-gui.desktop" "$d/kappa-gui.desktop"
  install -m 644 "$here/icon-256.png" "$d/kappa-gui.png"
  install -m 644 "$repo/LGPL-LICENSE" "$d/"
  readme "$d/README.txt" "Linux $arch"
  cat >> "$d/README.txt" <<'EOT'

Install for the current user (~/.local/bin, the menu entry and its icon):
  ./install.sh            (./install.sh --uninstall removes them)
It needs a desktop with X11 or Wayland and Vulkan or OpenGL (Mesa is enough);
the file dialogs use the XDG desktop portal (xdg-desktop-portal).
EOT
  cat > "$d/install.sh" <<'EOT'
#!/bin/sh
# Install the Kappa GUI for the current user: ~/.local/bin/kappa-gui(-server),
# its menu entry and icon (XDG directories); --uninstall removes them
set -eu
here=$(cd "$(dirname "$0")" && pwd)
bin=${XDG_BIN_HOME:-$HOME/.local/bin}
data=${XDG_DATA_HOME:-$HOME/.local/share}
if [ "${1:-}" = --uninstall ]; then
  rm -f "$bin/kappa-gui" "$bin/kappa-gui-server" "$data/applications/kappa-gui.desktop" \
    "$data/icons/hicolor/256x256/apps/kappa-gui.png"
  echo "removed"; exit 0
fi
mkdir -p "$bin" "$data/applications" "$data/icons/hicolor/256x256/apps"
cp "$here/kappa-gui" "$here/kappa-gui-server" "$bin/"
sed "s|^Exec=kappa-gui|Exec=$bin/kappa-gui|" "$here/kappa-gui.desktop" > "$data/applications/kappa-gui.desktop"
cp "$here/kappa-gui.png" "$data/icons/hicolor/256x256/apps/kappa-gui.png"
command -v update-desktop-database > /dev/null && update-desktop-database "$data/applications" 2> /dev/null || true
echo "installed $bin/kappa-gui (make sure $bin is on PATH)"
EOT
  chmod 755 "$d/install.sh"
  ( cd "$work" && tar -czf "$out/$name.tar.gz" "$name" )
  sha "$name.tar.gz"
  if [ "$appimage" = --appimage ]; then
    tool=${APPIMAGETOOL:-$(command -v appimagetool || true)}
    [ -n "$tool" ] || { echo "no appimagetool (APPIMAGETOOL)" >&2; exit 1; }
    app="$work/Kappa.AppDir"
    mkdir -p "$app/usr/bin" "$app/usr/share/applications" "$app/usr/share/icons/hicolor/256x256/apps"
    install -m 755 "$d/kappa-gui" "$d/kappa-gui-server" "$app/usr/bin/"
    install -m 644 "$here/kappa-gui.desktop" "$app/kappa-gui.desktop"
    install -m 644 "$here/kappa-gui.desktop" "$app/usr/share/applications/kappa-gui.desktop"
    install -m 644 "$here/icon-256.png" "$app/kappa-gui.png"
    install -m 644 "$here/icon-256.png" "$app/usr/share/icons/hicolor/256x256/apps/kappa-gui.png"
    cat > "$app/AppRun" <<'EOT'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
exec "$here/usr/bin/kappa-gui" "$@"
EOT
    chmod 755 "$app/AppRun"
    img="Kappa-$version-$arch.AppImage"
    # no FUSE needed for the tool itself (CI runners, containers)
    ARCH=$arch APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream "$app" "$out/$img" > "$work/appimagetool.log" 2>&1 \
      || { cat "$work/appimagetool.log" >&2; exit 1; }
    sha "$img"
  fi
  ;;
macos)
  name="kappa-gui-$version-macos-$arch"
  d="$work/$name"; app="$d/Kappa.app/Contents"
  mkdir -p "$app/MacOS" "$app/Resources"
  install -m 755 "$src/kappa-gui" "$app/MacOS/kappa-gui"
  install -m 755 "$src/kappa-gui-server" "$d/kappa-gui-server"
  strip_bins "$app/MacOS/kappa-gui" "$d/kappa-gui-server"
  sed "s/@VERSION@/${version#v}/g" "$here/Info.plist.in" > "$app/Info.plist"
  if command -v iconutil > /dev/null && command -v sips > /dev/null; then
    set=$work/kappa-gui.iconset; mkdir -p "$set"
    for s in 16 32 128 256 512; do
      sips -z $s $s "$here/icon-512.png" --out "$set/icon_${s}x${s}.png" > /dev/null
      s2=$((s * 2))
      if [ $s2 -le 512 ]; then sips -z $s2 $s2 "$here/icon-512.png" --out "$set/icon_${s}x${s}@2x.png" > /dev/null; fi
    done
    iconutil -c icns "$set" -o "$app/Resources/kappa-gui.icns"
  else
    echo "no iconutil/sips (not on macOS): the bundle has no icon" >&2
  fi
  install -m 644 "$repo/LGPL-LICENSE" "$d/"
  readme "$d/README.txt" "macOS $arch"
  cat >> "$d/README.txt" <<'EOT'

Kappa.app is not signed or notarised: macOS refuses to open it at first.
Open it with right click > Open (then Open), or remove the quarantine flag:
  xattr -dr com.apple.quarantine Kappa.app
Then move it to /Applications if you like.
EOT
  ( cd "$work" && if command -v ditto > /dev/null; then ditto -c -k --keepParent "$name" "$out/$name.zip"; else zip_dir "$out/$name.zip" "$name"; fi )
  sha "$name.zip"
  ;;
windows)
  name="kappa-gui-$version-windows-$arch"
  d="$work/$name"; mkdir -p "$d"
  cp "$src/kappa-gui.exe" "$src/kappa-gui-server.exe" "$d/"
  cp "$repo/LGPL-LICENSE" "$d/"
  readme "$d/README.txt" "Windows $arch"
  cat >> "$d/README.txt" <<'EOT'

Unzip anywhere and run kappa-gui.exe (not signed: Windows SmartScreen may ask
for confirmation, "More info" > "Run anyway"). The KappaSwitchman engine is
not available on Windows (KappaSwitchman is Unix only).
EOT
  ( cd "$work" && zip_dir "$out/$name.zip" "$name" )
  sha "$name.zip"
  ;;
web)
  [ -f "$src/index.html" ] || { echo "$src: no index.html (run web/build.sh)" >&2; exit 1; }
  name="kappa-gui-web-$version"
  cp -R "$src" "$work/$name"
  cp "$repo/LGPL-LICENSE" "$work/$name/"
  ( cd "$work" && zip_dir "$out/$name.zip" "$name" )
  sha "$name.zip"
  ;;
*) usage ;;
esac
