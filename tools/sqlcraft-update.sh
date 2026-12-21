#!/usr/bin/env bash
# Install or update SQLCraft from the latest GitHub release (Bazzite / Fedora / any Flatpak desktop).
#   sqlcraft-update.sh            install or update if a newer release exists
#   sqlcraft-update.sh --force    reinstall the latest release even if it is current
#   sqlcraft-update.sh --check    only say whether an update is available
set -euo pipefail

REPO="LoganHoney/SQLCraft"
APP_ID="io.github.loganhoney.SQLCraft"
MODE="${1:-}"

need() { command -v "$1" >/dev/null || { echo "Missing '$1'." >&2; exit 1; }; }
need curl; need flatpak; need sha256sum; need python3

echo "Checking the latest SQLCraft release..."
release_json="$(curl -fsSL -H 'Accept: application/vnd.github+json' "https://api.github.com/repos/$REPO/releases/latest")"
read -r tag asset_url sums_url < <(python3 -c '
import json, sys
d = json.load(sys.stdin)
assets = {a["name"]: a["browser_download_url"] for a in d.get("assets", [])}
tag = d["tag_name"]
name = "sqlcraft-%s-linux-x86_64.flatpak" % tag.lstrip("v")
print(tag, assets.get(name) or assets.get("SQLCraft.flatpak", "-"), assets.get("SHA256SUMS.txt", "-"))
' <<<"$release_json")
latest="${tag#v}"

installed="$(flatpak info --user "$APP_ID" 2>/dev/null | awk -F': *' '/^ *Version:/{print $2; exit}' || true)"
[ -z "$installed" ] && installed="$(flatpak info "$APP_ID" 2>/dev/null | awk -F': *' '/^ *Version:/{print $2; exit}' || true)"
echo "Installed: ${installed:-none}    Latest: $latest"

if [ "$installed" = "$latest" ] && [ "$MODE" != "--force" ]; then
    echo "SQLCraft is up to date."
    exit 0
fi
[ "$MODE" = "--check" ] && { echo "Update available."; exit 0; }
[ "$asset_url" = "-" ] && { echo "Release $tag has no Flatpak bundle." >&2; exit 1; }
[ "$sums_url" = "-" ] && { echo "Release $tag has no SHA256SUMS.txt; refusing to install unverified." >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
file="$work/$(basename "$asset_url")"
echo "Downloading $(basename "$asset_url")..."
curl -fL --retry 3 -o "$file" "$asset_url"
curl -fsSL --retry 3 -o "$work/SHA256SUMS.txt" "$sums_url"

echo "Verifying checksum..."
(cd "$work" && sha256sum -c SHA256SUMS.txt --ignore-missing --strict) | grep -q ': OK' \
    || { echo "Checksum FAILED; not installing." >&2; exit 1; }

# The freedesktop runtime comes from Flathub; make sure the user has it as a remote.
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo

echo "Installing..."
flatpak install --user --noninteractive --reinstall "$file"
echo "SQLCraft $latest installed. Run it from the app menu or: flatpak run $APP_ID"
