#!/usr/bin/env bash
# The fast pre-push check: formatting, types, the frontend's tests and build, then the whole Rust
# workspace (rustfmt, Clippy with warnings as errors, and tests). It fails if any step does, and
# names the steps that failed last.
#
#   scripts/check.sh
set -euo pipefail
cd "$(dirname "$0")/.."

# rustup's proxies, so rust-toolchain.toml picks the compiler even if another Rust is on PATH.
if [ -d "$HOME/.cargo/bin" ]; then export PATH="$HOME/.cargo/bin:$PATH"; fi

started=$SECONDS
failed=()
step() {
  echo
  echo "== $1"
}

# Each step gets a process group of its own, so an interrupt reaches only this script, and stop()
# below finds every step's processes still in place to take down.
set -m

# front <name> <command...>: a step whose output shows as it runs. It's waited on, not run in the
# foreground, because bash handles a signal at once only while it waits.
front() {
  step "$1"
  "${@:2}" < /dev/null &
  wait $! || {
    failed+=("$1")
    return 1
  }
}

# front, for a step that's only worth running while every step like it, and the build, passed.
rust_ok=true
rust() {
  if $rust_ok; then
    front "$@" || rust_ok=false
  else
    step "$1"
    echo "Not run: a step it needs failed."
  fi
}

# back <name> <command...>: a step that runs beside the others. Its output waits in a file for
# the end, so no two steps' lines mix.
names=()
pids=()
logs=$(mktemp -d)
back() {
  "${@:2}" < /dev/null > "$logs/${#pids[@]}" 2>&1 &
  names+=("$1")
  pids+=($!)
}

# However the script ends, nothing it started runs on. A step is a tree of processes (bunx, node,
# rustc), which on Windows only taskkill takes down whole.
stop() {
  # A second interrupt mustn't cut this short.
  trap '' HUP INT TERM
  local pid
  for pid in $(jobs -pr); do
    if [ -r "/proc/$pid/winpid" ]; then
      taskkill //F //T //PID "$(< "/proc/$pid/winpid")" > /dev/null 2>&1 || true
    fi
    kill -- "-$pid" 2> /dev/null || true
  done
  wait
  rm -rf "$logs"
}
trap stop EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# vue-tsc under Bun skips .vue files without saying so, so the typecheck wants a real Node, and
# `bun run` stands Bun in for a missing one.
if [ "$(node -e 'process.stdout.write(typeof Bun)' 2> /dev/null)" != undefined ]; then
  echo "No Node on PATH, which the typecheck needs for .vue files. Install Node 22+." >&2
  exit 1
fi
vue_tsc=(node node_modules/vue-tsc/bin/vue-tsc.js)

# Near instant when nothing changed, and keeps packages in step with bun.lock.
bun install --frozen-lockfile --silent

# The app embeds dist/ when it compiles, so this comes before the Rust steps.
front "Frontend build" bun run vite build || rust_ok=false

back "Prettier" bunx prettier --check .
back "Typecheck" "${vue_tsc[@]}" --noEmit
# The app's project leaves out the tests and the Vite config, which have their own.
back "Typecheck: tests" "${vue_tsc[@]}" -p tsconfig.test.json --noEmit
back "Typecheck: Vite config" bunx tsc -p tsconfig.node.json --noEmit
back "Frontend and script tests" bun test src scripts

front "rustfmt" cargo fmt --all --check || true
rust "Clippy" cargo clippy --workspace --all-targets -- -D warnings
# The Mac's code, checked from here: compiled, but not linked, which only a Mac can. Its one build
# script in Objective-C needs a Mac too, so its library is named instead of built. Its own target
# folder keeps the two systems' builds from waiting on each other.
mac=aarch64-apple-darwin
if [ "$(uname)" != Darwin ] && rustup target list --installed | grep -q "$mac"; then
  rust "Clippy: macOS" env CARGO_TARGET_DIR=target/mac cargo clippy --workspace --all-targets \
    --target "$mac" \
    --config "target.$mac.objc2_exception_helper_0_1.rustc-link-lib=[\"objc\"]" -- -D warnings
fi
# --tests leaves out linking the examples, which Clippy has compiled, and doctests, which there are
# none of: add `cargo test --workspace --doc` with the first one.
rust "Rust tests" cargo test --workspace --tests

for i in "${!pids[@]}"; do
  wait "${pids[$i]}" || failed+=("${names[$i]}")
  step "${names[$i]}"
  cat "$logs/$i"
done

echo
if [ ${#failed[@]} -gt 0 ]; then
  printf 'Failed: %s\n' "${failed[@]}" >&2
  exit 1
fi
echo "All checks passed in $((SECONDS - started))s."
