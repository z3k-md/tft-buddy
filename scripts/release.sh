#!/usr/bin/env bash
# Releases develop: runs every check, bumps the version, and fast-forwards main to it, which builds
# and publishes the release (.github/workflows/release.yml). Installed copies update themselves.
#
#   scripts/release.sh 0.2.0
#
# Write the version's section on top of CHANGELOG.md and land it on develop first. Run this from a
# clean checkout of origin/develop. The version already in Cargo.toml goes out without a bump, as
# long as it was never published.
set -euo pipefail
cd "$(dirname "$0")/.."

version=${1:?usage: scripts/release.sh <version>}

git fetch -q origin
if [ -n "$(git status --porcelain)" ]; then
  echo "There are uncommitted changes." >&2
  exit 1
fi
if [ "$(git rev-parse HEAD)" != "$(git rev-parse origin/develop)" ]; then
  echo "This checkout isn't at origin/develop." >&2
  exit 1
fi

if [ "$(bun scripts/release.ts tag)" != "v$version" ]; then
  bun scripts/release.ts bump "$version"
  cargo update --workspace --quiet
fi
bun scripts/release.ts notes
if ! scripts/check.sh; then
  git checkout -q -- Cargo.toml Cargo.lock package.json
  echo "Not released: the checks failed." >&2
  exit 1
fi
if [ -n "$(git status --porcelain)" ]; then
  git commit -qam "chore: release $version"
  git push -q origin HEAD:develop
fi
git push -q origin HEAD:main
echo "Releasing $version: https://github.com/z3k-md/tft-buddy/actions/workflows/release.yml"
