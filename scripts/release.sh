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

# However it ends, a version bump that isn't on develop yet is taken back, so the next try starts
# from a clean checkout again.
start=$(git rev-parse HEAD)
bump=(Cargo.toml Cargo.lock package.json)
undo() {
  # A second interrupt mustn't cut this short.
  trap '' HUP INT TERM
  git reset -q --soft "$start"
  git checkout -q "$start" -- "${bump[@]}"
  echo "Not released: the version bump is undone." >&2
}
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

if [ "$(bun scripts/release.ts tag)" != "v$version" ]; then
  trap undo EXIT
  bun scripts/release.ts bump "$version"
  cargo update --workspace --quiet
fi
bun scripts/release.ts notes
scripts/check.sh
if [ -n "$(git status --porcelain)" ]; then
  git commit -qm "chore: release $version" -- "${bump[@]}"
  git push -q origin HEAD:develop
fi
trap - EXIT
git push -q origin HEAD:main
echo "Releasing $version: https://github.com/z3k-md/tft-buddy/actions/workflows/release.yml"
