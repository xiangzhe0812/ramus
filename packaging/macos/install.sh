#!/bin/sh
# Installs or updates Ramus from the latest GitHub release:
#
#   curl -fsSL https://raw.githubusercontent.com/xiangzhe0812/ramus/main/packaging/macos/install.sh | sh
#
# Ramus is not signed with an Apple Developer ID, so a copy downloaded in a browser is
# stopped by macOS on every update. curl doesn't mark what it downloads as "from the
# internet", so a copy installed this way opens without the warning.
#
# The disk image is checked against the release's SHA-256 checksum before anything is
# replaced. RAMUS_APPLICATIONS installs into another folder (for trying the script out).
set -eu

repo=xiangzhe0812/ramus
applications=${RAMUS_APPLICATIONS:-/Applications}
app="$applications/Ramus.app"

fail() {
  echo "ramus install: $*" >&2
  exit 1
}

[ "$(uname -s)" = Darwin ] || fail "Ramus runs on macOS only."
[ "$(uname -m)" = arm64 ] || fail "Ramus is built for Apple Silicon (arm64) only."
[ -d "$applications" ] && [ -w "$applications" ] || fail "can't write to $applications."
if pgrep -fq "^$app/Contents/MacOS/Ramus"; then
  fail "Ramus is running. Quit it (⌘Q), then run this again."
fi

# The latest release's address ends in its tag, such as …/releases/tag/v0.5.1.
latest=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest") ||
  fail "couldn't reach GitHub."
tag=${latest##*/}
version=${tag#v}
case $version in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) fail "couldn't work out the latest version (got '$tag')." ;;
esac

installed=$(defaults read "$app/Contents/Info" CFBundleShortVersionString 2>/dev/null || true)
if [ "$installed" = "$version" ]; then
  echo "Ramus $version is already installed."
  exit 0
fi

work=$(mktemp -d)
mounted=""
cleanup() {
  [ -z "$mounted" ] || hdiutil detach -quiet "$mounted" || true
  rm -rf "$work"
}
trap cleanup EXIT

dmg="Ramus-$version-arm64.dmg"
echo "Downloading Ramus ${version}…"
curl -fsSL -o "$work/$dmg" "https://github.com/$repo/releases/download/$tag/$dmg" ||
  fail "couldn't download $dmg."
curl -fsSL -o "$work/SHA256SUMS.txt" "https://github.com/$repo/releases/download/$tag/SHA256SUMS.txt" ||
  fail "couldn't download the checksum file."

# Only the line for this disk image, so a checksum file listing other files still works.
grep " $dmg\$" "$work/SHA256SUMS.txt" > "$work/expected.txt" ||
  fail "the checksum file doesn't list $dmg."
(cd "$work" && shasum -a 256 -c -s expected.txt) ||
  fail "$dmg doesn't match its checksum; nothing was installed."

mounted="$work/volume"
mkdir "$mounted"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mounted" "$work/$dmg" ||
  { mounted=""; fail "couldn't open $dmg."; }
[ -d "$mounted/Ramus.app" ] || fail "$dmg has no Ramus.app in it."

# Copy beside the old app first, so a failed copy leaves the old one in place.
staged="$applications/.Ramus.app.installing"
rm -rf "$staged"
ditto "$mounted/Ramus.app" "$staged" || { rm -rf "$staged"; fail "couldn't copy Ramus.app."; }
rm -rf "$app"
mv "$staged" "$app"

echo "Installed Ramus $version in $applications."
