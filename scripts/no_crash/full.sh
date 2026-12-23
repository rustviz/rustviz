#!/bin/bash
# full.sh OUT [JOBS] [run.py arguments...]
#
# Render every outside program with this checkout's plugin and write OUT/table.tsv,
# OUT/summary.md and OUT/constructs/constructs.md. Everything it needs is downloaded, at pinned commits.
# Downloaded programs are compiled and drawn, never run.
#   PLUGIN_BIN=dir   use the driver in dir instead of building this checkout's
#   SOURCES=dir      where downloads and the program set live (default OUT/sources; reusable)
#   LIMIT=n          only n programs of each group, picked with a fixed seed
#   KNOWN=file       the failures that are known: exit 1 on any other (known-failures.tsv)
# Resumable: programs already in OUT/table.tsv are skipped.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); root=$(cd "$here/../.." && pwd)
mkdir -p "$1"; out=$(cd "$1" && pwd); shift
jobs=${1:-$(getconf _NPROCESSORS_ONLN)}; [ $# -gt 0 ] && shift
src=${SOURCES:-$out/sources}; mkdir -p "$src"; src=$(cd "$src" && pwd)
export TMPDIR=$out/tmp; mkdir -p "$TMPDIR"

channel=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' "$root/rust-toolchain.toml")
export PATH=$PATH:$HOME/.cargo/bin
rustup toolchain list | grep -q "^$channel" ||
  rustup toolchain install "$channel" --profile minimal -c rust-src -c rustc-dev -c llvm-tools-preview
tc=$(rustup run "$channel" rustc --print sysroot)
[ -d "$tc/lib/rustlib/src/rust/library/core" ] || rustup component add rust-src --toolchain "$channel"
commit=$("$tc/bin/rustc" -vV | sed -n 's/^commit-hash: //p')

fetch() { # dir url commit folder
  [ "$(cat "$src/$1.commit" 2>/dev/null)" = "$3" ] && return
  mkdir -p "$src/$1"; git -C "$src/$1" init -q
  git -C "$src/$1" sparse-checkout set --cone $4
  git -C "$src/$1" fetch -q --depth 1 --filter=blob:none "$2" "$3"
  git -C "$src/$1" -c remote.origin.url="$2" -c remote.origin.promisor=true checkout -q FETCH_HEAD
  echo "$3" > "$src/$1.commit"
}
if [ ! -s "$src/set/index.tsv" ]; then
  fetch rust https://github.com/rust-lang/rust "$commit" "tests/ui"
  # The books' commits are the ones this nightly's source tree names.
  book() { git -C "$src/rust" ls-tree FETCH_HEAD "src/doc/$1" | awk '{print $3}'; }
  fetch reference https://github.com/rust-lang/reference "$(book reference)" src
  fetch rbe https://github.com/rust-lang/rust-by-example "$(book rust-by-example)" src
  fetch rustlings https://github.com/rust-lang/rustlings e636ebeffee74f77b0bb1d6efa6e3f530447fa51 solutions
  "$here/extract_docs.sh" "$tc" "$src/reference" "$src/rbe" "$src/doc"
  python3 -I "$here/collect.py" --ui "$src/rust/tests/ui" --doc "$src/doc" --rustlings "$src/rustlings/solutions" --out "$src/set"
fi

if [ -z "${PLUGIN_BIN:-}" ]; then
  (cd "$root" && cargo "+$channel" install --locked --path rustviz-plugin --root "$out/plugin" --target-dir "$out/target" --jobs "$jobs")
  PLUGIN_BIN=$out/plugin/bin
fi

status=0
for group in doc-rbe doc-reference rustlings doc-std doc-alloc doc-core ui-stable ui-feature; do
  python3 -I "$here/run.py" --index "$src/set/index.tsv" --out "$out" --bin "$PLUGIN_BIN" --toolchain "$tc" \
    --jobs "$jobs" --shuffle 5669 --group $group ${LIMIT:+--limit $LIMIT} "$@" || status=$?
  [ $status -le 1 ] || exit $status
done
# A busy machine makes programs slow: those again, one at a time.
python3 -I "$here/run.py" --index "$src/set/index.tsv" --out "$out" --bin "$PLUGIN_BIN" --toolchain "$tc" --jobs 1 --again slow || true
verdict=0
python3 -I "$here/summary.py" "$out/table.tsv" ${KNOWN:+--known "$KNOWN"} | tee "$out/summary.md" || verdict=$?
# Which constructs of Rust these programs have, and which none that is drawn
# has (OUT/constructs/constructs.md). A small set (LIMIT) lacks many.
python3 -I "$here/constructs.py" --index "$src/set/index.tsv" --table "$out/table.tsv" --toolchain "$tc" \
  --out "$out/constructs" --jobs "$jobs" | tee -a "$out/summary.md" || true
exit $verdict
