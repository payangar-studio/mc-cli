#!/usr/bin/env bash
# Spike: link the plugin into Krita's resources and enable it.
# FIXME: fake. Assumes the apt Krita (~/.local/share/krita, ~/.config/kritarc).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dir=~/.local/share/krita/pykrita
mkdir -p "$dir"
ln -sfn "$here/mc_textures" "$dir/mc_textures"
ln -sfn "$here/mc_textures.desktop" "$dir/mc_textures.desktop"
rc=~/.config/kritarc
touch "$rc"
if ! grep -q '^\[python\]' "$rc"; then printf '\n[python]\n' >> "$rc"; fi
grep -q '^enable_mc_textures=' "$rc" || sed -i '/^\[python\]/a enable_mc_textures=true' "$rc"
echo "installed in $dir"
