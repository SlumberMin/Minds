#!/bin/bash
# Offline fixtures only. The mock AppImage has a header and no executable code.
set -euo pipefail
entry=$(cd "$(dirname "$0")" && pwd)/install.sh
root=$(mktemp -d "${TMPDIR:-/tmp}/minds fixture.XXXXXXXX")
trap 'rm -rf -- "$root"' EXIT
export HOME="$root/home" TMPDIR="$root/tmp" FIXTURES="$root"
mkdir "$HOME" "$TMPDIR" "$root/bin"
hash() {
  if command -v sha256sum >/dev/null; then sha256sum < "$1"
  else shasum -a 256 < "$1"
  fi | awk '{print $1}'
}

checks=0
check() {
  local result=0 match=$1
  shift
  bash "$entry" "$@" > "$root/log" 2>&1 || result=$?
  if [[ $match == Verified || $match == Installed || $match == 'Already installed' ]]; then
    [[ $result == 0 ]] || { cat "$root/log"; exit 1; }
  else
    [[ $result != 0 ]] || { cat "$root/log"; exit 1; }
  fi
  grep -Fq -- "$match" "$root/log" || { cat "$root/log"; exit 1; }
  checks=$((checks + 1))
}

linux=x86_64-unknown-linux-gnu
mac=aarch64-apple-darwin
name=Minds_1.2.3_amd64.AppImage
dmg=Minds_1.2.3_aarch64.dmg
manifest=manifest-$linux.txt
printf '\177ELF0000AI\002' > "$root/$name"
printf 'koly%0508d' 0 > "$root/$dmg"
sha=$(hash "$root/$name")
commit=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
header() { printf 'ref=v1.2.3\nsha=%s\ntarget=%s\n' "$commit" "$1"; }
header "$mac" > "$root/manifest-$mac.txt"
printf '%s  %s\n' "$(hash "$root/$dmg")" "$dmg" >> "$root/manifest-$mac.txt"
args=(--verify-only --fixture-dir "$root" --version 1.2.3)
check Verified "${args[@]}" --target "$mac"
check 'requires a directory' --fixture-dir "$root" --version v1.2.3
check 'only allowed' --target "$linux"
check 'stable version' --verify-only --version v1.2.3-rc1
check 'requires a value' --version

args+=(--target "$linux")
header "$linux" > "$root/$manifest"
printf '%s *%s\n%s *%s\n' "$sha" "$name" "$sha" "$manifest" >> "$root/$manifest"
check Verified "${args[@]}"
printf '%s  %s\n' "$sha" "$name" >> "$root/$manifest"
check 'Duplicate' "${args[@]}"
header "$mac" > "$root/$manifest"
printf '%s  %s\n' "$sha" "$name" >> "$root/$manifest"
check 'Invalid manifest header' "${args[@]}"
header "$linux" > "$root/$manifest"
printf '%s  minds_1.2.3_amd64.deb\n' "$sha" >> "$root/$manifest"
check 'Missing checksum' "${args[@]}"
printf '%s  ../%s\n' "$sha" "$name" >> "$root/$manifest"
check 'Malformed' "${args[@]}"
header "$linux" > "$root/$manifest"
printf '%s  %s\n' "$sha" "$name" >> "$root/$manifest"
printf 'bad' >> "$root/$name"
check 'SHA-256 mismatch' "${args[@]}"
printf '\177ELF0000AI\002' > "$root/$name"
check Verified "${args[@]}"
[[ ! -e $HOME/.local && ! -e $HOME/Applications ]]

# Simulate GitHub locally to exercise auto-detection and publication in a
# disposable Linux HOME. There is no download override in the installer.
if [[ $(uname -sm) == 'Linux x86_64' && $EUID != 0 ]]; then
  cat > "$root/bin/curl" <<'MOCK'
#!/bin/bash
set -eu
while [[ $1 != --output ]]; do shift; done
out=$2
case "${!#}" in
  */releases/latest|*/releases/tags/v1.2.3) cp "$FIXTURES/release" "$out" ;;
  */commits/v1.2.3) cp "$FIXTURES/commit" "$out" ;;
  */releases/download/v1.2.3/*) cp "$FIXTURES/$(basename "${!#}")" "$out" ;;
  *) exit 2 ;;
esac
MOCK
  chmod 700 "$root/bin/curl"
  export PATH="$root/bin:$PATH"
  asset() {
    printf '{"name":"%s","state":"uploaded","digest":"sha256:%s","browser_download_url":"https://github.com/SlumberMin/Minds/releases/download/v1.2.3/%s"}' \
      "$1" "$(hash "$root/$1")" "$1"
  }
  release() {
    printf '{"tag_name":"v1.2.3","draft":false,"prerelease":false,"assets":[%s,%s%s]}\n' \
      "$(asset "$manifest")" "$(asset "$name")" "$1" > "$root/release"
  }
  release ",$(asset "$name")"
  check 'exactly one' --verify-only
  release ''
  printf 'wrong' > "$root/commit"
  check 'commit does not match' --verify-only
  printf '%s' "$commit" > "$root/commit"
  check Verified --verify-only
  dest="$HOME/.local/bin/Minds.AppImage"
  [[ ! -e $dest ]]
  check Installed --version v1.2.3
  [[ -x $dest && $(hash "$dest") == "$sha" ]]
  check 'Already installed'
  printf 'keep' > "$dest"
  check 'existing'
  [[ $(cat "$dest") == keep ]]
  mv "$dest" "$root/other"
  ln -s "$root/other" "$dest"
  check 'existing'
  [[ -L $dest && $(cat "$root/other") == keep ]]
fi
printf '%s shell fixture checks passed.\n' "$checks"
