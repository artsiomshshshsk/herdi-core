#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
nice -n 10 cargo build --locked --release -p herdi-core
bin="${HERDI_INSTALL_DIR:-$HOME/.local/bin}"
mkdir -p "$bin"
if [ "$(uname -s)" = Darwin ]; then
  app="target/release/Herdi Core.app"
  rm -rf "$app"
  sh scripts/mac-bundle target/release/herdi-core "$app"
  bash scripts/mac-sign "$app"
  "$app/Contents/MacOS/herdi-core" --herdi-install-bundle "$app/Contents/MacOS/herdi-core" "$bin/herdi-core"
else
  install -m 755 target/release/herdi-core "$bin/herdi-core.new"
  mv -f "$bin/herdi-core.new" "$bin/herdi-core"
fi
[ -e "$bin/hdi" ] || [ -L "$bin/hdi" ] || ln -s herdi-core "$bin/hdi"
sh scripts/restart-core.sh "$bin/herdi-core"
