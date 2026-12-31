#!/bin/sh
# Frostfall desktop installer (Linux).
#
#   ./install.sh                  install for the current user into ~/.local
#   ./install.sh --uninstall      remove the user-level install
#   PREFIX=/usr/local sudo ./install.sh   system-wide install
#
# Installs the binary, a .desktop launcher and the icon so Frostfall shows up
# in your application menu / dock like any other native app.
set -eu

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin/frostfall"
APPS="$PREFIX/share/applications"
ICONS="$PREFIX/share/icons/hicolor/scalable/apps"
DESKTOP="$APPS/frostfall.desktop"
ICON="$ICONS/frostfall.svg"

refresh_caches() {
    if command -v update-desktop-database >/dev/null 2>&1 && [ -d "$APPS" ]; then
        update-desktop-database "$APPS" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -d "$PREFIX/share/icons/hicolor" ]; then
        gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
    fi
}

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$BIN" "$DESKTOP" "$ICON"
    refresh_caches
    echo "Removed Frostfall from $PREFIX"
    exit 0
fi

for f in frostfall frostfall.desktop frostfall.svg; do
    if [ ! -f "$HERE/$f" ]; then
        echo "error: $f not found next to install.sh" >&2
        exit 1
    fi
done

install -d "$PREFIX/bin" "$APPS" "$ICONS"
install -m 755 "$HERE/frostfall" "$BIN"
install -m 644 "$HERE/frostfall.desktop" "$DESKTOP"
install -m 644 "$HERE/frostfall.svg" "$ICON"

# Point the launcher straight at the installed binary (desktop sessions do not
# always have ~/.local/bin on PATH).
sed -i "s|^Exec=frostfall$|Exec=$BIN|" "$DESKTOP"
refresh_caches

echo "Installed Frostfall to $PREFIX"
echo "  binary:   $BIN"
echo "  launcher: $DESKTOP"
echo "  icon:     $ICON"
echo "Look for 'Frostfall' in your application menu, or run: $BIN"
