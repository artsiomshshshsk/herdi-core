#!/bin/sh
# Installs herdi-core (hdi) from GitHub Releases:
#
#   curl -fsSL https://raw.githubusercontent.com/artsiomshshshsk/herdi-core/master/distribution/install.sh | sh
#
set -eu

repo=${HERDI_CORE_REPO:-artsiomshshshsk/herdi-core}
releases=${HERDI_CORE_RELEASES_URL:-https://github.com/$repo/releases}
bin=${HERDI_INSTALL_DIR:-$HOME/.local/bin}

say() { printf '%s\n' "$*"; }
fail() { say "herdi-core: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || fail "needs $1"; }
need curl
need tar

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=macos ;;
  *) fail "herdi-core runs on Linux and macOS" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  arm64 | aarch64) arch=aarch64 ;;
  *) fail "no build for $(uname -m)" ;;
esac
if [ "$os" = macos ] && [ "$arch" = x86_64 ]; then
  if [ "$(sysctl -n hw.optional.arm64 2>/dev/null || true)" = 1 ] ||
     [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
    arch=aarch64
  fi
fi
target="$os-$arch"

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp" "$bin/herdi-core.staged"' EXIT

if [ -n "${HERDI_CORE_VERSION:-}" ]; then
  manifest="$releases/download/v${HERDI_CORE_VERSION#v}/manifest.json"
else
  manifest="$releases/latest/download/manifest.json"
fi
curl -fsSL "$manifest" -o "$tmp/manifest.json" || fail "cannot reach $manifest"
flat=$(tr -d '\n ' < "$tmp/manifest.json")
entry=$(printf '%s' "$flat" | sed -n "s/.*\"$target\":{\([^}]*\)}.*/\1/p")
url=$(printf '%s' "$entry" | sed -n 's/.*"url":"\([^"]*\)".*/\1/p')
want=$(printf '%s' "$entry" | sed -n 's/.*"sha256":"\([^"]*\)".*/\1/p')
version=$(printf '%s' "$flat" | sed -n 's/.*"version":"\([^"]*\)".*/\1/p')
[ -n "$url" ] && [ -n "$want" ] || fail "no build for $target in $manifest"

curl -fsSL "$url" -o "$tmp/herdi-core.tar.gz" || fail "download failed: $url"
[ "$(sha256 "$tmp/herdi-core.tar.gz")" = "$want" ] || fail "download checksum mismatch; try again"
tar -xzf "$tmp/herdi-core.tar.gz" -C "$tmp"
core=$tmp/herdi-core
if ! "$core" --version >/dev/null 2>&1; then
  mkdir -p "$bin"
  core=$bin/herdi-core.staged
  cp "$tmp/herdi-core" "$core" && chmod 755 "$core" || fail "cannot stage herdi-core in $bin"
  "$core" --version >/dev/null 2>&1 || fail "downloaded herdi-core does not run on this machine"
fi
mkdir -p "$bin"

bundle=0
if [ "$os" = macos ] && [ "$(id -u)" != 0 ]; then
  case "$bin" in "$HOME"/*) bundle=1 ;; esac
fi
if [ "$bundle" = 1 ] && [ -x "$tmp/Herdi Core.app/Contents/MacOS/herdi-core" ]; then
  action=installed
  [ ! -x "$bin/herdi-core" ] || action=updated
  bundled="$tmp/Herdi Core.app/Contents/MacOS/herdi-core"
  /usr/bin/codesign --verify --strict -R '=identifier "dev.herdi.core"' "$tmp/Herdi Core.app" || fail "invalid Herdi Core bundle signature"
  "$bundled" --herdi-install-bundle "$bundled" "$bin/herdi-core" || fail "installing Herdi Core.app failed"
  if [ "$action" = updated ]; then
    "$bin/herdi-core" server restart >/dev/null || fail "restarting herdi-core failed"
  fi
  say "herdi-core $version $action as Herdi Core.app."
elif [ -x "$bin/herdi-core" ]; then
  "$bin/herdi-core" update --from "$core" --force >/dev/null || fail "updating $bin/herdi-core failed"
  say "herdi-core updated to $version."
else
  cp "$core" "$bin/herdi-core.new"
  chmod 755 "$bin/herdi-core.new"
  mv -f "$bin/herdi-core.new" "$bin/herdi-core"
  say "herdi-core $version installed into $bin/herdi-core."
fi
if ! command -v hdi >/dev/null 2>&1 && [ ! -e "$bin/hdi" ]; then
  ln -s herdi-core "$bin/hdi"
fi

case ":$PATH:" in
  *":$bin:"*) ;;
  *) say "Add $bin to your PATH to use herdi-core and hdi." ;;
esac
