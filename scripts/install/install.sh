#!/bin/bash
# Bash 3.2 (including the macOS system shell) or newer.
set -euo pipefail
umask 077
export LC_ALL=C

die() { printf 'Minds: %s\n' "$*" >&2; exit 1; }
usage() {
  cat <<'USAGE'
Usage: bash install.sh [--version vX.Y.Z] [--verify-only]
       bash install.sh --verify-only [--target TARGET] [--version vX.Y.Z --fixture-dir DIR]
Targets: aarch64-apple-darwin, x86_64-unknown-linux-gnu
USAGE
}

api=https://api.github.com/repos/SlumberMin/Minds
releases=https://github.com/SlumberMin/Minds/releases/download
verify=0
version=
fixture=
target=
while (( $# )); do
  case "$1" in
    --verify-only) verify=1 ;;
    --version|--fixture-dir|--target)
      [[ $# -ge 2 && -n $2 && $2 != --* ]] || die "$1 requires a value"
      case "$1" in
        --version) version=$2 ;;
        --fixture-dir) fixture=$2 ;;
        --target) target=$2 ;;
      esac
      shift ;;
    -h|--help) usage; exit 0 ;;
    *) usage >&2; die "unknown option: $1" ;;
  esac
  shift
done

if [[ -n $fixture ]]; then
  [[ $verify == 1 && -n $version && -d $fixture ]] ||
    die '--fixture-dir requires a directory, --version and --verify-only'
  fixture=$(cd -- "$fixture" && pwd -P)
fi
if [[ -n $version ]]; then
  [[ $version == v* ]] || version=v$version
  stable='^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'
  [[ $version =~ $stable ]] || die 'expected a stable version such as v0.2.0'
fi
if [[ -n $target ]]; then
  [[ $verify == 1 ]] || die '--target is only allowed with --verify-only'
else
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
    Darwin-arm64) target=aarch64-apple-darwin ;;
    Darwin-x86_64)
      [[ $(sysctl -n hw.optional.arm64 2>/dev/null) == 1 ]] || die 'Intel Macs are unsupported'
      target=aarch64-apple-darwin ;;
    *) die 'requires macOS on Apple Silicon or Linux x64' ;;
  esac
fi
case "$target" in
  aarch64-apple-darwin) suffix=aarch64.dmg ;;
  x86_64-unknown-linux-gnu) suffix=amd64.AppImage ;;
  *) die "unsupported target: $target" ;;
esac
if [[ $verify == 0 ]]; then
  (( EUID != 0 )) || die 'run the installer as a regular user'
  [[ $HOME == /* && $HOME != / && -d $HOME ]] || die 'expected an absolute user home directory'
fi
command -v perl >/dev/null && perl -MJSON::PP -e 1 2>/dev/null ||
  die 'Perl with its JSON::PP standard module is required'
if command -v sha256sum >/dev/null; then
  hash=(sha256sum)
elif command -v shasum >/dev/null; then
  hash=(shasum -a 256)
else
  die 'sha256sum or shasum is required'
fi
sha256() { "${hash[@]}" < "$1" | awk '{print $1}'; }

package=
stage=
mounted=
work=$(mktemp -d "${TMPDIR:-/tmp}/minds.XXXXXXXX") || die 'cannot create temporary directory'
cleanup() {
  local result=$?
  trap - EXIT
  set +e
  if [[ -n $mounted ]]; then
    hdiutil detach "$mounted" >/dev/null || {
      printf 'Detach %s manually. Temporary files left in %s.\n' "$mounted" "$work" >&2
      exit 1
    }
  fi
  if [[ -n $stage ]]; then rm -rf -- "$stage" || result=1; fi
  # Never recurse into a volume if attach was interrupted before returning.
  rm -f -- "$work"/{release,assets,commit,manifest,check} || result=1
  if [[ -n $package ]]; then rm -f -- "$package" || result=1; fi
  if [[ -d $work/volume ]]; then rmdir "$work/volume" || result=1; fi
  rmdir "$work" || result=1
  exit "$result"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

download() {
  curl -q --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
    --connect-timeout 12 --max-time 600 --retry 2 --output "$2" -H "Accept: $3" "$1" ||
    die "download failed: $1"
}

# Never follow a URL or path supplied by a manifest. The fixed repository, tag
# and platform determine both filenames. API digests also cover the manifest.
manifest="manifest-$target.txt"
if [[ -z $fixture ]]; then
  selector=latest
  if [[ -n $version ]]; then selector="tags/$version"; fi
  download "$api/releases/$selector" "$work/release" application/vnd.github+json
  perl -MJSON::PP -0777 -e '
    my ($want, $manifest, $suffix, $base) = @ARGV;
    my $r = decode_json(<STDIN>);
    my $tag = $r->{tag_name};
    die "Expected a public stable release\n" unless
      defined $r->{draft} && !$r->{draft} && defined $r->{prerelease} && !$r->{prerelease} &&
      (!$want || $tag eq $want) && $tag =~ /\Av((?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2})\z/;
    my $file = "Minds_$1_$suffix";
    my @fields = ($tag);
    for my $name ($manifest, $file) {
      my @assets = grep { lc($_->{name}) eq lc($name) } @{$r->{assets}};
      die "Expected exactly one $name on GitHub release $tag\n" unless @assets == 1;
      my $a = $assets[0];
      die "Unexpected GitHub asset: $name\n" unless $a->{name} eq $name &&
        $a->{browser_download_url} eq "$base/$tag/$name" && $a->{state} eq "uploaded";
      my $digest = $a->{digest} // "-";
      die "Invalid GitHub digest for $name\n" unless $digest =~ /\A(?:sha256:[a-f0-9]{64}|-)\z/;
      push @fields, $digest;
    }
    print join(" ", @fields), "\n";
  ' "$version" "$manifest" "$suffix" "$releases" < "$work/release" > "$work/assets"
  read -r tag manifest_hash installer_hash < "$work/assets"
  download "$api/commits/$tag" "$work/commit" application/vnd.github.sha
else
  printf '%s\n' 'OFFLINE fixture check only. GitHub origin is not verified.'
  tag=$version
  manifest_hash=-
  installer_hash=-
fi
number=${tag#v}
installer="Minds_${number}_$suffix"

get_asset() {
  local name=$1 digest=$2 output=$3
  if [[ -n $fixture ]]; then
    [[ -f $fixture/$name && ! -L $fixture/$name ]] || die "missing fixture: $name"
    cp "$fixture/$name" "$output"
  else
    printf 'Downloading %s/%s/%s\n' "$releases" "$tag" "$name"
    download "$releases/$tag/$name" "$output" application/octet-stream
    if [[ $digest != - ]]; then
      [[ "sha256:$(sha256 "$output")" == "$digest" ]] || die "GitHub SHA-256 mismatch: $name"
    fi
  fi
}

get_asset "$manifest" "$manifest_hash" "$work/manifest"
# v0.1.x manifests also listed themselves and used both sha256sum separators.
perl -e '
  my ($tag, $target, $want, $manifest, $version) = @ARGV;
  my @lines = <STDIN>;
  s/\r?\n\z// for @lines;
  die "Invalid manifest header for $tag / $target\n" unless @lines >= 4 &&
    $lines[0] eq "ref=$tag" && $lines[2] eq "target=$target" && $lines[1] =~ /\Asha=([a-f0-9]{40})\z/;
  my $commit = $1;
  my %seen;
  for my $line (@lines[3..$#lines]) {
    die "Malformed manifest checksum\n" unless $line =~ /\A([a-fA-F0-9]{64}) [ *]([a-zA-Z0-9._-]+)\z/;
    my ($hash, $name) = (lc($1), $2);
    die "Duplicate manifest entry: $name\n" if exists $seen{$name};
    die "Unexpected manifest entry: $name\n" unless $name eq $want || $name eq $manifest ||
      ($target eq "x86_64-unknown-linux-gnu" && $name =~ /\A[Mm]inds_\Q$version\E_amd64\.deb\z/);
    $seen{$name} = $hash;
  }
  die "Missing checksum for $want\n" unless exists $seen{$want};
  print "$commit $seen{$want}\n";
' "$tag" "$target" "$installer" "$manifest" "$number" < "$work/manifest" > "$work/check"
read -r commit expected < "$work/check"
if [[ -z $fixture ]]; then
  [[ $commit == "$(< "$work/commit")" ]] || die "manifest commit does not match GitHub tag $tag"
fi
printf 'Release %s  commit %s  target %s\n' "$tag" "$commit" "$target"
package="$work/$installer"
get_asset "$installer" "$installer_hash" "$package"
[[ $(sha256 "$package") == "$expected" ]] || die "manifest SHA-256 mismatch: $installer"
if [[ $suffix == *.dmg ]]; then
  [[ $(wc -c < "$package") -ge 512 &&
     $(tail -c 512 "$package" | od -An -tx1 -N4 | tr -d ' \n') == 6b6f6c79 ]] || die 'invalid DMG trailer'
else
  [[ $(od -An -tx1 -N10 "$package" | tr -d ' \n') == 7f454c46????????4149 ]] || die 'invalid AppImage header'
fi
printf 'Verified %s  SHA-256 %s\n' "$installer" "$expected"
[[ $verify == 0 ]] || exit 0

exists() { [[ -e $1 || -L $1 ]]; }
if [[ $suffix == *.AppImage ]]; then
  dir=$HOME/.local/bin
  dest=$dir/Minds.AppImage
  if exists "$dest"; then
    if [[ -f $dest && ! -L $dest && -x $dest && $(sha256 "$dest") == "$expected" ]]; then
      printf 'Already installed: %s\n' "$dest"
      exit 0
    fi
    die "existing $dest differs or cannot be identified. Manage upgrades and downgrades manually."
  fi
  for other in "$dir/minds" "$dir/minds-desktop" /usr/bin/minds /usr/bin/minds-desktop /usr/local/bin/minds; do
    if exists "$other"; then die "existing $other. Check the installed version manually."; fi
  done
  mkdir -p "$dir"
  stage=$(mktemp -d "$dir/.minds.XXXXXXXX")
  cp "$package" "$stage/$installer"
  [[ $(sha256 "$stage/$installer") == "$expected" ]] || die 'AppImage copy failed verification'
  chmod 700 "$stage/$installer"
  # A hard link publishes the complete file atomically and never replaces a name.
  ln -T -- "$stage/$installer" "$dest" || die "cannot create $dest without replacing a file"
else
  dir=$HOME/Applications
  dest=$dir/Minds.app
  check_bundle() {
    local info="$1/Contents/Info.plist" id found binary
    [[ -d $1 && ! -L $1 && -f $info && ! -L $info ]] || die "unrecognized application: $1"
    id=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$info")
    found=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$info")
    [[ $id == app.minds.desktop && $found == "$number" ]] ||
      die "unexpected bundle or version at $1 ($id $found). Manage upgrades and downgrades manually."
    binary=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$info")
    [[ -n $binary && $binary != */* && -f $1/Contents/MacOS/$binary &&
       -x $1/Contents/MacOS/$binary && ! -L $1/Contents/MacOS/$binary ]] ||
      die "missing or invalid application executable at $1"
  }
  for other in "$dest" /Applications/Minds.app; do
    if exists "$other"; then
      check_bundle "$other"
      printf 'Already installed: %s\n' "$other"
      exit 0
    fi
  done
  mkdir -p "$dir" "$work/volume"
  stage=$(mktemp -d "$dir/.minds.XXXXXXXX")
  hdiutil attach -readonly -nobrowse -mountpoint "$work/volume" "$package" >/dev/null
  mounted=$work/volume
  check_bundle "$mounted/Minds.app"
  ditto "$mounted/Minds.app" "$stage/Minds.app"
  check_bundle "$stage/Minds.app"
  hdiutil detach "$mounted" >/dev/null
  mounted=
  mv -n "$stage/Minds.app" "$dir/"
  if exists "$stage/Minds.app"; then die "refusing to replace $dest"; fi
fi
printf 'Installed Minds %s. Open %s to complete setup.\n' "$tag" "$dest"
