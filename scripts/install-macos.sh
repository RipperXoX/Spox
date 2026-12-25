#!/bin/bash
# Spox'u Mac'e kurar veya günceller:
#   curl -fsSL https://raw.githubusercontent.com/RipperXoX/Spox/main/scripts/install-macos.sh | bash
#
# Son sürümü GitHub'dan indirir, SHA-256 özetini aynı sürümdeki listeyle karşılaştırır ve
# Spox.app'i /Applications klasörüne koyar. Yönetici parolası istemez.

set -euo pipefail

REPO_URL="https://github.com/RipperXoX/Spox"
ARCHIVE="Spox_universal.app.tar.gz"
CHECKSUMS="SHA256SUMS-macos.txt"

tmp=""

fail() {
  echo "Hata: $1" >&2
  exit 1
}

download() {
  curl -fL --proto '=https' --retry 3 --progress-bar -o "$2" "$1"
}

# Everything runs from here, so a script that was cut off while downloading does nothing.
main() {
  [ "$(uname -s)" = "Darwin" ] || fail "Bu betik yalnızca macOS içindir."

  local os_version major minor
  os_version="$(sw_vers -productVersion)"
  IFS=. read -r major minor _ <<< "$os_version.0"
  if [ "$major" -lt 13 ] || { [ "$major" -eq 13 ] && [ "$minor" -lt 3 ]; }; then
    fail "Spox için macOS 13.3 veya üzeri gerekir. Bu Mac'te $os_version var."
  fi

  if pgrep -xq spox; then
    fail "Spox şu an açık. Önce Spox'tan çık (⌘Q), sonra komutu yeniden çalıştır."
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
    fail "GitHub'a ulaşılamadı. İnternet bağlantını kontrol et."
  tag="${release_url##*/}"
  [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+ ]] || fail "Son sürüm bulunamadı."

  echo "Spox $tag indiriliyor..."
  download "$REPO_URL/releases/download/$tag/$CHECKSUMS" "$tmp/$CHECKSUMS" ||
    fail "$tag sürümünde macOS paketi yok ya da henüz hazır değil. Biraz sonra yeniden dene."
  download "$REPO_URL/releases/download/$tag/$ARCHIVE" "$tmp/$ARCHIVE" ||
    fail "Spox indirilemedi."

  local expected actual
  expected="$(awk -v name="$ARCHIVE" '$2 == name { print $1 }' "$tmp/$CHECKSUMS")"
  actual="$(shasum -a 256 "$tmp/$ARCHIVE" | awk '{ print $1 }')"
  if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
    fail "İndirilen dosya doğrulanamadı, hiçbir şey kurulmadı. Yeniden dene."
  fi

  tar -xzf "$tmp/$ARCHIVE" -C "$tmp"
  [ -d "$tmp/Spox.app" ] || fail "İndirilen arşivde Spox.app yok."

  # Copy the new version next to the old one first, so a failed copy leaves the old one alone.
  local staged="$target/.Spox-yeni.app"
  rm -rf "$staged"
  mv "$tmp/Spox.app" "$staged" || fail "Spox şuraya kopyalanamadı: $target"
  rm -rf "${target:?}/Spox.app" || fail "Eski sürüm silinemedi: $target/Spox.app"
  mv "$staged" "$target/Spox.app"

  echo "Spox $tag kuruldu: $target/Spox.app"
  open "$target/Spox.app"
}

main "$@"
