#!/usr/bin/env bash
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/bump-version.sh"
failures=0
workspaces=$(mktemp -d)
trap 'rm -rf "$workspaces"' EXIT

new_workspace() {
  local root
  root=$(mktemp -d "$workspaces/workspace.XXXXXX")
  mkdir -p "$root/scripts" "$root/crates/demo/src"
  cp "$script" "$root/scripts/"
  printf '[workspace]\nresolver = "3"\nmembers = ["crates/*"]\n' > "$root/Cargo.toml"
  printf '[package]\nname = "laravel-demo"\nversion = "0.1.3"\nedition = "2024"\n\n[package.metadata.demo]\nversion = "1.0.0"\n' \
    > "$root/crates/demo/Cargo.toml"
  touch "$root/crates/demo/src/lib.rs"
  printf '%b' "$1" > "$root/crates/demo/CHANGELOG.md"
  echo "$root"
}

expect() {
  if [ "$2" != "$3" ]; then
    echo "FAIL: $1"
    echo "  expected: $3"
    echo "  actual:   $2"
    failures=$((failures + 1))
  else
    echo "ok: $1"
  fi
}

version_of() {
  awk -F '"' '/^version = / { print $2; exit }' "$1/crates/demo/Cargo.toml"
}

root=$(new_workspace '# Changelog\n\n## Unreleased\n\n- Fix.\n\n## 0.1.3 - 2026-01-01\n\n- Old.\n')
"$root/scripts/bump-version.sh" demo patch > /dev/null
expect "patch bumps the last number" "$(version_of "$root")" "0.1.4"
expect "Unreleased becomes the dated version" "$(sed -n 3p "$root/crates/demo/CHANGELOG.md")" "## 0.1.4 - $(date +%Y-%m-%d)"
expect "older sections stay" "$(sed -n 7p "$root/crates/demo/CHANGELOG.md")" "## 0.1.3 - 2026-01-01"
expect "only the package version changes" "$(grep -c 'version = "1.0.0"' "$root/crates/demo/Cargo.toml")" "1"
expect "Cargo.lock follows" "$(grep -A1 'name = "laravel-demo"' "$root/Cargo.lock" | tail -n 1)" 'version = "0.1.4"'

root=$(new_workspace '# Changelog\n\n## Unreleased\n\n- Break.\n')
"$root/scripts/bump-version.sh" laravel-demo minor > /dev/null
expect "minor resets the patch and accepts the package name" "$(version_of "$root")" "0.2.0"

root=$(new_workspace '# Changelog\n\n## Unreleased\n\n- Exact.\n')
"$root/scripts/bump-version.sh" demo 1.0.0 > /dev/null
expect "an exact version is used as given" "$(version_of "$root")" "1.0.0"

root=$(new_workspace '# Changelog\n\n## 0.1.3\n\n- Old.\n')
expect "no Unreleased section fails" "$("$root/scripts/bump-version.sh" demo patch > /dev/null 2>&1; echo $?)" "1"
expect "and changes nothing" "$(version_of "$root")" "0.1.3"

root=$(new_workspace '# Changelog\n\n## Unreleased\n\n## 0.1.3\n\n- Old.\n')
expect "an empty Unreleased section fails" "$("$root/scripts/bump-version.sh" demo patch > /dev/null 2>&1; echo $?)" "1"

root=$(new_workspace '# Changelog\n\n## Unreleased\n\n- Fix.\n')
expect "an unknown bump fails" "$("$root/scripts/bump-version.sh" demo huge > /dev/null 2>&1; echo $?)" "1"
expect "an unknown crate fails" "$("$root/scripts/bump-version.sh" nope patch > /dev/null 2>&1; echo $?)" "1"
expect "an exact version with trailing text fails" "$("$root/scripts/bump-version.sh" demo '1.2.3 junk' > /dev/null 2>&1; echo $?)" "1"
expect "and changes nothing" "$(version_of "$root")" "0.1.3"

root=$(new_workspace '# Changelog\n\n## Unreleased\n\n- Stable.\n')
sed -i.bak 's/^version = "0.1.3"$/version = "0.2.0-beta.1"/' "$root/crates/demo/Cargo.toml"
expect "patch on a pre-release fails" "$("$root/scripts/bump-version.sh" demo patch > /dev/null 2>&1; echo $?)" "1"
"$root/scripts/bump-version.sh" demo 0.2.0 > /dev/null
expect "an exact version works on a pre-release" "$(version_of "$root")" "0.2.0"

[ "$failures" -eq 0 ]
