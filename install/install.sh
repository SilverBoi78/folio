#!/bin/sh
set -eu

REPO="${FOLIO_REPO:-SilverBoi78/folio}"
API="${FOLIO_API:-https://api.github.com}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="$DATA_HOME/folio"
APP="$APP_DIR/Folio.AppImage"
BIN_DIR="$HOME/.local/bin"
DESKTOP_FILE="$DATA_HOME/applications/folio.desktop"

say() { printf '%s\n' "$*"; }
fail() { printf 'folio install: %s\n' "$*" >&2; exit 1; }

usage() {
    cat <<EOF
Installs Folio, the local-first notes app, from the latest release on GitHub.

Usage: install.sh [--deb | --appimage] [--uninstall]

  --deb        install the .deb package with apt (Debian, Ubuntu, Mint, Pop!_OS)
  --appimage   install the AppImage for this user only, without sudo
  --uninstall  remove an AppImage install (a .deb is removed with: sudo apt remove folio)

Without a choice, Debian-based systems get the .deb and everything else gets the AppImage.
EOF
}

fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --retry 3 -o "$2" "$1"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$2" "$1"
    else
        fail "this needs curl or wget."
    fi
}

asset_url() {
    grep -o '"browser_download_url": *"[^"]*"' "$1" | sed 's/.*"\(http[^"]*\)"$/\1/' | grep -- "$2\$" | head -n 1
}

uninstall() {
    rm -f "$APP" "$BIN_DIR/folio" "$DESKTOP_FILE"
    rmdir "$APP_DIR" 2>/dev/null || true
    find "$DATA_HOME/icons/hicolor" -name 'folio*.png' -path '*/apps/*' -delete 2>/dev/null || true
    say "Removed Folio. Your notes are still in ~/.local/share/net.folio-notes.desktop."
}

mode=""
for arg in "$@"; do
    case "$arg" in
        --deb) mode=deb ;;
        --appimage) mode=appimage ;;
        --uninstall) uninstall; exit 0 ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
done

[ "$(uname -s)" = Linux ] || fail "this script is for Linux. On Windows, use install.ps1."
case "$(uname -m)" in
    x86_64|amd64) ;;
    *) fail "Folio's Linux builds are for x86-64 only so far (this machine is $(uname -m))." ;;
esac

if [ -z "$mode" ]; then
    if command -v apt-get >/dev/null 2>&1 && command -v dpkg >/dev/null 2>&1; then
        mode=deb
    else
        mode=appimage
    fi
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT INT TERM

say "Looking up the latest Folio release…"
fetch "$API/repos/$REPO/releases/latest" "$tmp/release.json" ||
    fail "couldn't reach GitHub. Check your connection, or download Folio from https://github.com/$REPO/releases."
version="$(grep -o '"tag_name": *"[^"]*"' "$tmp/release.json" | sed 's/.*"\([^"]*\)"$/\1/')"

if [ "$mode" = deb ]; then
    url="$(asset_url "$tmp/release.json" '_amd64.deb')"
    [ -n "$url" ] || fail "release $version has no .deb. Try --appimage."
    say "Downloading Folio $version (.deb)…"
    fetch "$url" "$tmp/folio.deb"
    chmod 644 "$tmp/folio.deb"
    sudo=""
    [ "$(id -u)" -eq 0 ] || sudo="sudo"
    say "Installing with apt (it may ask for your password)…"
    $sudo apt-get install -y "$tmp/folio.deb"
    say ""
    say "Folio $version is installed. Open it from your applications menu."
    exit 0
fi

url="$(asset_url "$tmp/release.json" '_amd64.AppImage')"
[ -n "$url" ] || fail "release $version has no AppImage."
say "Downloading Folio $version (AppImage)…"
fetch "$url" "$tmp/Folio.AppImage"
chmod 755 "$tmp/Folio.AppImage"

mkdir -p "$APP_DIR" "$BIN_DIR" "$(dirname "$DESKTOP_FILE")"
mv -f "$tmp/Folio.AppImage" "$APP"
ln -sf "$APP" "$BIN_DIR/folio"

(
    cd "$tmp"
    "$APP" --appimage-extract '*.desktop' >/dev/null 2>&1 || true
    "$APP" --appimage-extract 'usr/share/icons/*' >/dev/null 2>&1 || true
)
icon="folio"
entry="$(find "$tmp/squashfs-root" -maxdepth 1 -name '*.desktop' 2>/dev/null | head -n 1)"
if [ -n "$entry" ]; then
    icon="$(sed -n 's/^Icon=//p' "$entry" | head -n 1)"
fi
if [ -d "$tmp/squashfs-root/usr/share/icons" ]; then
    mkdir -p "$DATA_HOME/icons"
    cp -R "$tmp/squashfs-root/usr/share/icons/." "$DATA_HOME/icons/"
fi
cat > "$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=Folio
Comment=Notes you can share with friends, offline first
Exec=$APP %U
Icon=$icon
Terminal=false
Categories=Office;
MimeType=x-scheme-handler/folio;
StartupWMClass=Folio
EOF
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$(dirname "$DESKTOP_FILE")" >/dev/null 2>&1 || true
fi

say ""
say "Folio $version is installed. Open it from your applications menu, or run: folio"
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) say "(~/.local/bin isn't on your PATH, so the menu entry is the easy way in.)" ;;
esac
if ! ldconfig -p 2>/dev/null | grep -q 'libfuse\.so\.2'; then
    say ""
    say "AppImages need FUSE 2, which this system doesn't seem to have. Install it if Folio doesn't open:"
    say "  Fedora: sudo dnf install fuse-libs    Arch: sudo pacman -S fuse2    openSUSE: sudo zypper install libfuse2"
fi
