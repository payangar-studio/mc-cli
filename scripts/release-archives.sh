#!/usr/bin/env bash
# Archives every binary of the workspace built for $TARGET, one archive each
# next to its checksum, and lists them in assets.txt for the release.
# Usage: release-archives.sh tar.gz|zip
# A new binary crate is released without changing this script.
set -euo pipefail

format=$1
version="${GITHUB_REF_NAME#v}"
dir="target/${TARGET}/release"

# jq ends its lines with CRLF on Windows.
bins=$(cargo metadata --no-deps --format-version 1 --locked |
  jq -r '.packages[].targets[] | select(.kind | index("bin")) | .name' | tr -d '\r')
if [[ -z "$bins" ]]; then
  echo "::error::The workspace has no binary to release."
  exit 1
fi

for bin in $bins; do
  archive="${bin}-${version}-${TARGET}.${format}"
  case "$format" in
    tar.gz) tar -czf "$archive" -C "$dir" "$bin" ;;
    # 7-Zip ships with the Windows runners.
    zip) (cd "$dir" && 7z a -tzip -bso0 "$OLDPWD/$archive" "$bin.exe") ;;
    *) echo "::error::Unknown archive format: $format"; exit 1 ;;
  esac
  sha256sum "$archive" > "$archive.sha256"
  printf '%s\n' "$archive" "$archive.sha256" >> assets.txt
done
