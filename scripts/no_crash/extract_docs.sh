#!/bin/bash
# extract_docs.sh TOOLCHAIN_DIR REFERENCE_DIR RBE_DIR OUT
# The code examples of core, alloc, std, the Reference and Rust by Example,
# as rustdoc's doctest JSON (OUT/*.json).
#
# Never hand rustdoc a .md file: it ignores --output-format=doctest there and
# compiles AND RUNS every example. The Markdown is wrapped in a crate of
# `#[doc = include_str!(..)]` modules instead, which only extracts. A canary
# example that would write a file is extracted first to prove it.
set -euo pipefail
tc=$1 reference=$(cd "$2" && pwd) rbe=$(cd "$3" && pwd); mkdir -p "$4"; out=$(cd "$4" && pwd)
work=$(mktemp -d); cd "$work"
export DYLD_LIBRARY_PATH=$tc/lib LD_LIBRARY_PATH=$tc/lib RUSTC_BOOTSTRAP=1
host=$("$tc/bin/rustc" -vV | sed -n 's/^host: //p')
export STD_ENV_ARCH=${host%%-*}
doctests() { "$tc/bin/rustdoc" -Zunstable-options --output-format=doctest "$@"; }

printf '```rust\nfn main() { std::fs::write("%s/ran", "").unwrap(); }\n```\n' "$work" > canary.md
printf '#![doc = include_str!("%s/canary.md")]\n' "$work" > canary.rs
doctests --edition 2024 --crate-name canary canary.rs > canary.json
grep -q '"doctests":\[{' canary.json || { echo "the canary example wasn't extracted" >&2; exit 1; }
[ ! -e ran ] || { echo "rustdoc RAN the canary: stop, this toolchain doesn't only extract" >&2; exit 1; }

markdown() { # name edition dir
  # One module per page, named after it: collect.py reads the name back
  # (rustdoc gives some examples the wrapper's file name, not the page's).
  local f m
  while IFS= read -r f; do
    m=${f#"$3/src/"}; m=${m%.md}
    printf '#[doc = include_str!("%s")] pub mod page_%s {}\n' "$f" "${m//[^A-Za-z0-9]/_}"
  done < <(find "$3/src" -name '*.md' | sort) > "$1.rs"
  doctests --edition "$2" --crate-name "$1" "$1.rs" > "$out/$1.json"
}
library() { # name, then --extern flags
  local c=$1; shift
  doctests --edition 2024 --crate-name "$c" -Zforce-unstable-if-unmarked "$@" \
    --cfg 'feature="backtrace"' "$tc/lib/rustlib/src/rust/library/$c/src/lib.rs" > "$out/$c.json"
}
externs=()
for n in core alloc libc hashbrown cfg_if std_detect rustc_demangle miniz_oxide addr2line object unwind panic_unwind panic_abort; do
  for f in "$tc/lib/rustlib/$host/lib/lib$n"-*.rlib; do
    [ -e "$f" ] && externs+=(--extern "$n=${f%.rlib}.rmeta")
  done
done
library core & a=$!; library alloc & b=$!; library std "${externs[@]}" & c=$!
markdown reference 2024 "$reference" & d=$!; markdown rbe 2021 "$rbe" & e=$!
for p in $a $b $c $d $e; do wait $p; done
wc -c "$out"/*.json
