#!/bin/sh
set -eu

dest="${FOLIO_BACKUP_DIR:-/var/backups/folio}"
keep="${FOLIO_BACKUP_KEEP:-14}"
compose_dir="${FOLIO_COMPOSE_DIR:-}"

mkdir -p "$dest"

if [ -n "$compose_dir" ]; then
	compose() { docker compose --project-directory "$compose_dir" "$@"; }
	archive=$(compose exec -T folio folio-server backup --out /data/backups)
	compose cp "folio:$archive" "$dest/"
	compose exec -T folio rm -f "$archive"
	archive="$dest/$(basename "$archive")"
else
	chown folio:folio "$dest"
	chmod 700 "$dest"
	archive=$(sudo -u folio FOLIO_DATA="${FOLIO_DATA:-/var/lib/folio}" \
		/usr/local/bin/folio-server backup --out "$dest")
fi

ls -1t "$dest"/folio-backup-*.tar.gz | tail -n +"$((keep + 1))" | xargs -r rm -f
echo "$archive"
