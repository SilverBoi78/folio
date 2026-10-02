#!/bin/sh
set -eu

REPO="${FOLIO_REPO:-SilverBoi78/folio}"
API="${FOLIO_API:-https://api.github.com}"
BIN=/usr/local/bin/folio-server
DATA=/var/lib/folio
UNIT=/etc/systemd/system/folio-server.service
PORT=8443

say() { printf '%s\n' "$*"; }
fail() { printf 'folio-server install: %s\n' "$*" >&2; exit 1; }

usage() {
    cat <<EOF
Installs the Folio server and runs it with systemd, so people can share workspaces.

Usage: install-server.sh [--public-url https://notes.example.com]

Without --public-url, the server is set up for this local network: it listens on port $PORT
and serves HTTPS with its own certificate. Folio checks that certificate by the fingerprint in
the address the server prints, so nothing has to be bought or configured.

With --public-url, it is set up behind a reverse proxy such as Caddy, the way
docs/self-hosting.md describes for a VPS with a domain name.

Running it again updates the server and keeps its data and settings.
EOF
}

public_url=""
while [ $# -gt 0 ]; do
    case "$1" in
        --public-url) [ $# -ge 2 ] || fail "--public-url needs an address"; public_url="$2"; shift 2 ;;
        --public-url=*) public_url="${1#*=}"; shift ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
done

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
    grep -o '"browser_download_url": *"[^"]*"' "$1" | sed 's/.*"\(http[^"]*\)"$/\1/' | grep -- "/$2\$" | head -n 1
}

[ "$(uname -s)" = Linux ] || fail "this script is for Linux. On Windows, use install-server.ps1."
if ! command -v systemctl >/dev/null 2>&1 || [ ! -d /run/systemd/system ]; then
    fail "this needs systemd. Without it, follow the Docker steps in docs/self-hosting.md."
fi
case "$(uname -m)" in
    x86_64|amd64) arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    *) fail "there's no server build for $(uname -m) yet." ;;
esac

if [ "$(id -u)" -ne 0 ]; then
    command -v sudo >/dev/null 2>&1 || fail "run this as root."
    say "This installs a system service, so it needs sudo."
    tmp_self="$(mktemp)"
    if [ -f "$0" ] && [ "$(basename "$0")" = install-server.sh ]; then
        cp "$0" "$tmp_self"
    else
        fetch "https://github.com/$REPO/releases/latest/download/install-server.sh" "$tmp_self"
    fi
    if [ -n "$public_url" ]; then
        exec sudo FOLIO_REPO="$REPO" FOLIO_API="$API" sh "$tmp_self" --public-url "$public_url"
    else
        exec sudo FOLIO_REPO="$REPO" FOLIO_API="$API" sh "$tmp_self"
    fi
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT INT TERM

say "Looking up the latest Folio release…"
fetch "$API/repos/$REPO/releases/latest" "$tmp/release.json" ||
    fail "couldn't reach GitHub. Check the connection, or download folio-server-linux-$arch from https://github.com/$REPO/releases."
version="$(grep -o '"tag_name": *"[^"]*"' "$tmp/release.json" | sed 's/.*"\([^"]*\)"$/\1/')"
url="$(asset_url "$tmp/release.json" "folio-server-linux-$arch")"
sum_url="$(asset_url "$tmp/release.json" "folio-server-linux-$arch.sha256")"
if [ -z "$url" ] || [ -z "$sum_url" ]; then
    fail "release $version has no server for $arch."
fi

say "Downloading folio-server $version for $arch…"
fetch "$url" "$tmp/folio-server-linux-$arch"
fetch "$sum_url" "$tmp/folio-server-linux-$arch.sha256"
(cd "$tmp" && sha256sum -c "folio-server-linux-$arch.sha256" >/dev/null) ||
    fail "the download doesn't match its checksum. Try again."

if ! id folio >/dev/null 2>&1; then
    nologin=/usr/sbin/nologin
    [ -x "$nologin" ] || nologin=/sbin/nologin
    useradd --system --home-dir "$DATA" --shell "$nologin" folio
fi
install -d -o folio -g folio -m 700 "$DATA"

was_running=no
systemctl is-active --quiet folio-server 2>/dev/null && was_running=yes
[ "$was_running" = yes ] && systemctl stop folio-server
install -m 755 "$tmp/folio-server-linux-$arch" "$BIN"

as_folio() { runuser -u folio -- env FOLIO_DATA="$DATA" "$BIN" "$@"; }

if [ ! -f "$DATA/folio.toml" ]; then
    if [ -n "$public_url" ]; then
        as_folio init --public-url "$public_url" --listen 127.0.0.1:8080 >/dev/null
    else
        as_folio init --lan >/dev/null
    fi
fi

cat > "$UNIT" <<EOF
[Unit]
Description=Folio sync server
After=network-online.target
Wants=network-online.target

[Service]
User=folio
Group=folio
Environment=FOLIO_DATA=$DATA
ExecStart=$BIN serve
Restart=on-failure
RestartSec=2
StateDirectory=folio
StateDirectoryMode=0700
UMask=0077
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
RestrictNamespaces=yes
RestrictSUIDSGID=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
SystemCallArchitectures=native

[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload
systemctl enable --now folio-server >/dev/null 2>&1 || systemctl restart folio-server

lan=no
grep -q '^self_signed_tls = true' "$DATA/folio.toml" && lan=yes
if [ "$lan" = yes ]; then
    port="$(sed -n 's/^listen = ".*:\([0-9]*\)"$/\1/p' "$DATA/folio.toml")"
    port="${port:-$PORT}"
    if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q '^Status: active'; then
        ufw allow "$port/tcp" comment 'Folio server' >/dev/null && say "Opened port $port in ufw."
    elif command -v firewall-cmd >/dev/null 2>&1 && firewall-cmd --state >/dev/null 2>&1; then
        firewall-cmd --quiet --permanent --add-port="$port/tcp" && firewall-cmd --quiet --reload &&
            say "Opened port $port in firewalld."
    fi
fi

say ""
say "folio-server $version is running (systemctl status folio-server)."

if as_folio user list 2>/dev/null | grep -q '^No accounts yet'; then
    if [ -r /dev/tty ] && [ -w /dev/tty ]; then
        say ""
        printf 'Make your account now. Username (leave empty to skip): ' > /dev/tty
        read -r username < /dev/tty || username=""
        if [ -n "$username" ]; then
            as_folio user add "$username" < /dev/tty > /dev/tty || say "That didn't work; you can try again with the command below."
        fi
    fi
fi

say ""
if [ "$lan" = yes ]; then
    say "In Folio, choose Add a server and paste this address:"
    say "  $(as_folio address)"
    say ""
    say "Give this computer a fixed address on your network (a DHCP reservation in your router),"
    say "so the address keeps working. Invite links work the same way: Folio's Share dialog makes them."
else
    say "Point your reverse proxy at 127.0.0.1:8080 (docs/self-hosting.md has a Caddyfile), then add"
    say "  $public_url"
    say "in Folio with Add a server."
fi
say ""
say "Commands run as the folio user, for example:"
say "  sudo -u folio FOLIO_DATA=$DATA $BIN user add <username>"
say "  sudo -u folio FOLIO_DATA=$DATA $BIN invite"
