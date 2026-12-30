#!/bin/bash
# Installs or updates Spox on a Mac:
#   curl -fsSL https://raw.githubusercontent.com/RipperXoX/Spox/main/scripts/install-macos.sh | bash
#
# Gets the latest release from GitHub, compares its SHA-256 checksum with the list in the same
# release and puts Spox.app into /Applications. It does not ask for an administrator password.

set -euo pipefail

REPO_URL="https://github.com/RipperXoX/Spox"
ARCHIVE="Spox_universal.app.tar.gz"
CHECKSUMS="SHA256SUMS-macos.txt"

tmp=""

fail() {
  echo "Error: $1" >&2
  exit 1
}

download() {
  curl -fL --proto '=https' --retry 3 --progress-bar -o "$2" "$1"
}

# Everything runs from here, so a script that was cut off while downloading does nothing.
main() {
  [ "$(uname -s)" = "Darwin" ] || fail "This script is only for macOS."

  local os_version major minor
  os_version="$(sw_vers -productVersion)"
  IFS=. read -r major minor _ <<< "$os_version.0"
  if [ "$major" -lt 13 ] || { [ "$major" -eq 13 ] && [ "$minor" -lt 3 ]; }; then
    fail "Spox needs macOS 13.3 or later. This Mac has $os_version."
  fi

  if pgrep -xq spox; then
    fail "Spox is open. Quit it first (⌘Q), then run the command again."
  fi

  local target="/Applications"
  if [ ! -w "$target" ]; then
    target="$HOME/Applications"
    mkdir -p "$target"
  fi

  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT

  # Look the version up once, so both files come from the same release.
  local release_url tag
  release_url="$(curl -fsSLI --proto '=https' -o /dev/null -w '%{url_effective}' "$REPO_URL/releases/latest")" ||
    fail "GitHub could not be reached. Check your internet connection."
  tag="${release_url##*/}"
  [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+ ]] || fail "The latest release was not found."

  echo "Downloading Spox $tag..."
  download "$REPO_URL/releases/download/$tag/$CHECKSUMS" "$tmp/$CHECKSUMS" ||
    fail "$tag has no macOS package, or it is not ready yet. Try again a little later."
  download "$REPO_URL/releases/download/$tag/$ARCHIVE" "$tmp/$ARCHIVE" ||
    fail "Spox could not be downloaded."

  local expected actual
  expected="$(awk -v name="$ARCHIVE" '$2 == name { print $1 }' "$tmp/$CHECKSUMS")"
  actual="$(shasum -a 256 "$tmp/$ARCHIVE" | awk '{ print $1 }')"
  if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
    fail "The download could not be verified, so nothing was installed. Try again."
  fi

  tar -xzf "$tmp/$ARCHIVE" -C "$tmp"
  [ -d "$tmp/Spox.app" ] || fail "The downloaded archive has no Spox.app."

  # Copy the new version next to the old one first, so a failed copy leaves the old one alone.
  local staged="$target/.Spox-new.app"
  rm -rf "$staged"
  mv "$tmp/Spox.app" "$staged" || fail "Spox could not be copied to $target"
  rm -rf "${target:?}/Spox.app" || fail "The old version could not be removed: $target/Spox.app"
  mv "$staged" "$target/Spox.app"

  echo "Spox $tag is installed: $target/Spox.app"
  open "$target/Spox.app"
}

main "$@"
