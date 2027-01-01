#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

SUBMODULE="$ROOT/vendor/mtkclient"
if [[ ! -f "$SUBMODULE/pyproject.toml" || ! -f "$SUBMODULE/mtk_gui.py" ]]; then
  echo "MTKClient submodule is missing. Clone with --recurse-submodules." >&2
  exit 1
fi

VERSION="$(python3 -c 'import tomllib; print(tomllib.load(open("vendor/mtkclient/pyproject.toml", "rb"))["project"]["version"])')"
EXPECTED="2.1.4"
if [[ "$VERSION" != "$EXPECTED" ]]; then
  echo "Unexpected MTKClient version: $VERSION (expected $EXPECTED)" >&2
  exit 1
fi

PACKAGE="moto-g8-power-lite-flasher"
ARCH="$(dpkg --print-architecture)"
STAGE="$ROOT/.package-stage"
APP="$STAGE/opt/$PACKAGE"
rm -rf "$STAGE" "$ROOT/dist"
mkdir -p "$APP/python" "$STAGE/usr/bin" "$STAGE/usr/share/applications" "$STAGE/usr/share/doc/$PACKAGE" "$ROOT/dist"

python3 -m pip install --break-system-packages --disable-pip-version-check \
  --no-warn-script-location --target "$APP/python" "$SUBMODULE"

cat > "$STAGE/usr/bin/mtkclient-gui" <<'LAUNCHER'
#!/bin/sh
set -eu
APP_DIR="/opt/moto-g8-power-lite-flasher"
export PYTHONPATH="$APP_DIR/python${PYTHONPATH:+:$PYTHONPATH}"
exec /usr/bin/python3 -c 'from mtkclient.mtk_gui import main; main()' "$@"
LAUNCHER
chmod 0755 "$STAGE/usr/bin/mtkclient-gui"

cat > "$STAGE/usr/share/applications/moto-g8-power-lite-flasher.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Moto G8 Power Lite Flasher (MTKClient)
Comment=Original MTKClient graphical interface for MediaTek devices
Exec=/usr/bin/mtkclient-gui
Icon=utilities-terminal
Terminal=false
Categories=System;Utility;
StartupNotify=true
DESKTOP

cp "$SUBMODULE/LICENSE" "$STAGE/usr/share/doc/$PACKAGE/LICENSE"
cat > "$STAGE/usr/share/doc/$PACKAGE/README.Debian" <<'DOC'
This package launches the original MTKClient Qt GUI from the pinned upstream
submodule. The upstream source and GUI are installed under /opt.

Run from the desktop menu or execute: mtkclient-gui

USB permissions may require the upstream udev rules and membership in the
appropriate system groups. See the upstream README-INSTALL.md.
DOC

mkdir -p "$STAGE/DEBIAN"
cat > "$STAGE/DEBIAN/control" <<CONTROL
Package: $PACKAGE
Version: 2.1.4-1
Section: utils
Priority: optional
Architecture: $ARCH
Maintainer: Recovery cel
Depends: python3 (>= 3.10), libusb-1.0-0, libfuse2t64, libgl1, libegl1, libdbus-1-3, libglib2.0-0t64, libfontconfig1, libfreetype6, libx11-6, libx11-xcb1, libxext6, libxrender1, libxi6, libsm6, libice6, libxcb-cursor0, libxcb-util1, libxcb-image0, libxcb-randr0, libxcb-render-util0, libxcb-xfixes0, libxcb-sync1, libxcb-shm0, libxcb-render0, libxcb-shape0, libxcb-icccm4, libxcb-keysyms1, libxcb-xinerama0, libxcb-xkb1, libxkbcommon-x11-0
Description: Moto G8 Power Lite Flasher using the original MTKClient GUI
 The original MTKClient Qt graphical interface and upstream Python backend,
 packaged for Debian Linux with its dependencies isolated under /opt.
CONTROL

dpkg-deb --build --root-owner-group "$STAGE" "$ROOT/dist/$PACKAGE-$VERSION-$ARCH.deb"
echo "Built: $ROOT/dist/$PACKAGE-$VERSION-$ARCH.deb"
