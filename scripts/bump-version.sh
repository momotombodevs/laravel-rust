#!/usr/bin/env bash
# Usage: scripts/bump-version.sh <crate> <patch|minor|major|X.Y.Z>
#
# Sets a new version for one crate and turns the `## Unreleased` section of its
# CHANGELOG.md into `## X.Y.Z - <today>`. <crate> is the folder in crates/
# (`pdf-merger`) or the package name (`laravel-pdf-merger`).
set -euo pipefail

if [ $# -ne 2 ]; then
  echo "Usage: $0 <crate> <patch|minor|major|X.Y.Z>" >&2
  exit 1
fi

root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/crates/${1#laravel-}"
manifest="$dir/Cargo.toml"
changelog="$dir/CHANGELOG.md"

if [ ! -f "$manifest" ]; then
  echo "No crate at crates/${1#laravel-}." >&2
  exit 1
fi

name=$(awk -F '"' '/^name = / { print $2; exit }' "$manifest")
current=$(awk -F '"' '/^version = / { print $2; exit }' "$manifest")
semver='^[0-9]+\.[0-9]+\.[0-9]+$'

if [[ $2 =~ $semver ]]; then
  next="$2"
elif [[ ! $2 =~ ^(patch|minor|major)$ ]]; then
  echo "The version must be patch, minor, major or X.Y.Z, not $2." >&2
  exit 1
elif [[ ! $current =~ $semver ]]; then
  echo "$name is at $current, so give the next version as X.Y.Z." >&2
  exit 1
else
  IFS=. read -r major minor patch <<< "$current"
  case "$2" in
    patch) next="$major.$minor.$((patch + 1))" ;;
    minor) next="$major.$((minor + 1)).0" ;;
    major) next="$((major + 1)).0.0" ;;
  esac
fi

if ! grep -q '^## Unreleased$' "$changelog"; then
  echo "Add a '## Unreleased' section with the changes to crates/${dir##*/}/CHANGELOG.md first." >&2
  exit 1
fi

if [ -z "$(awk '/^## / { found = ($2 == "Unreleased"); next } found && /[^[:space:]]/' "$changelog")" ]; then
  echo "The '## Unreleased' section of crates/${dir##*/}/CHANGELOG.md is empty." >&2
  exit 1
fi

tmp=$(mktemp)
awk -v next_version="$next" '!done && /^version = / { print "version = \"" next_version "\""; done = 1; next } { print }' "$manifest" > "$tmp"
cat "$tmp" > "$manifest"

awk -v heading="## $next - $(date +%Y-%m-%d)" '$0 == "## Unreleased" { print heading; next } { print }' "$changelog" > "$tmp"
cat "$tmp" > "$changelog"
rm "$tmp"

cargo update --workspace --quiet --manifest-path "$root/Cargo.toml"

echo "$name: $current -> $next"
echo "Next: run the checks in PUBLICAR.md, commit, and merge into main. The Release workflow publishes $name, tags it $name-v$next and creates its GitHub release."
