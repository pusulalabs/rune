#!/usr/bin/env bash
# Runs the Rune test suites HaritaCAD depends on, the way CI runs them, and
# optionally the same suites at a baseline commit so that a failure on the
# fork can be told apart from one upstream already has.
#
#   scripts/haritacad-test.sh                # this checkout only
#   scripts/haritacad-test.sh upstream/dev   # this checkout and its merge base
#                                            # with upstream/dev
#
# - Each test runs in its own process under cargo-nextest, so a test that
#   resets process-wide state (Wayland wire, GPU pool) cannot stall the
#   others, and a test that hangs is killed after 3 minutes and reported as
#   TIMEOUT instead of holding the run until an outer timeout fires.
# - The desktop session's display variables are dropped, as on CI's headless
#   runners, so no test reaches the live compositor.
# - Build output goes to a directory on disk. On hosts where /tmp is a tmpfs
#   a target directory there lives in RAM and pushes the machine into swap.
# - The baseline is the merge base, not the ref's tip, so commits upstream
#   landed after the fork point (test fixes included) do not show up as
#   differences. It builds into a target directory of its own: Cargo leaves
#   a path package's location out of its artifact hash, so two checkouts
#   sharing one directory reuse each other's stale artifacts.
#
# Environment overrides: RUNE_TEST_TARGET_DIR, RUNE_TEST_PACKAGES,
# RUNE_TEST_FEATURES, RUNE_TEST_JOBS.
set -euo pipefail

repo=$(git rev-parse --show-toplevel)
cache=${XDG_CACHE_HOME:-$HOME/.cache}/rune-haritacad-test
target_root=${RUNE_TEST_TARGET_DIR:-$cache/target}
packages=${RUNE_TEST_PACKAGES:-rune rune-core rune-edit rune-gpu rune-image rune-spell rune-text rune-mermaid rune-kit}
features=${RUNE_TEST_FEATURES-rune-kit/markdown,rune-kit/mermaid}
jobs=${RUNE_TEST_JOBS:-$(( ( $(nproc 2>/dev/null || sysctl -n hw.ncpu) + 1 ) / 2 ))}
baseline=${1:-}

case "$target_root" in
/tmp/* | /dev/shm/*)
  echo "refusing target dir $target_root: it may be RAM-backed" >&2
  exit 2
  ;;
esac
mkdir -p "$cache" "$target_root"

package_args=()
for package in $packages; do
  package_args+=(-p "$package")
done
if [ -n "$features" ]; then
  package_args+=(--features "$features")
fi

# Prints the failing and timed-out test names of one checkout, sorted, to
# "$2", and its full nextest output to "$2.log". "$3" names its target
# directory under the target root.
run_suite() {
  local checkout=$1 out=$2 target_dir=$target_root/$3 status=0
  echo "== testing $(git -C "$checkout" rev-parse --short HEAD) in $checkout"
  (
    cd "$checkout"
    env -u WAYLAND_DISPLAY -u DISPLAY CARGO_TARGET_DIR="$target_dir" CARGO_INCREMENTAL=0 \
      cargo nextest run --locked "${package_args[@]}" --lib \
      --tool-config-file "haritacad:$repo/scripts/haritacad-nextest.toml" \
      --profile haritacad -j "$jobs" --no-fail-fast
  ) >"$out.log" 2>&1 || status=$?
  # nextest exits 100 when tests fail; any other non-zero status means the
  # run itself broke (build error, bad arguments) and no list can be trusted.
  case $status in
  0 | 100) ;;
  *)
    echo "   nextest exited $status without running the suite; see $out.log" >&2
    tail -5 "$out.log" >&2
    exit "$status"
    ;;
  esac
  { grep -E '^\s+(FAIL|TIMEOUT|SIGSEGV|SIGABRT|ABORT)\b' "$out.log" || true; } |
    awk '{ print $(NF-1), $NF }' | sort -u >"$out"
  echo "   exit $status, $(wc -l <"$out") failing; log: $out.log"
}

stamp=$(date +%Y%m%d-%H%M%S)
head_out=$cache/$stamp-head.failures
run_suite "$repo" "$head_out" head

if [ -n "$baseline" ]; then
  base_tree=$cache/baseline
  git -C "$repo" worktree remove --force "$base_tree" 2>/dev/null || true
  base_commit=$(git -C "$repo" merge-base HEAD "$baseline")
  git -C "$repo" worktree add --quiet --detach "$base_tree" "$base_commit"
  base_out=$cache/$stamp-baseline.failures
  run_suite "$base_tree" "$base_out" baseline
  git -C "$repo" worktree remove --force "$base_tree"
  echo "== failing only here (caused by this checkout):"
  comm -23 "$head_out" "$base_out" | sed 's/^/   /'
  echo "== failing on both (pre-existing or environmental):"
  comm -12 "$head_out" "$base_out" | sed 's/^/   /'
  echo "== failing only on the merge base with $baseline:"
  comm -13 "$head_out" "$base_out" | sed 's/^/   /'
  [ -z "$(comm -23 "$head_out" "$base_out")" ]
else
  sed 's/^/   /' "$head_out"
  [ ! -s "$head_out" ]
fi
