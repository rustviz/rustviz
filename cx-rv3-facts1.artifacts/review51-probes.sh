#!/bin/bash
set -euo pipefail
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big/review-mir
mkdir -p "$B"
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
rustc --version --verbose
for p in "$A"/review51/*.rs; do
    rustc --edition 2024 --crate-type lib --emit metadata --out-dir "$B" -Awarnings \
        -Zdump-mir-dir="$B" -Zdump-mir=renumber -Zdump-mir-exclude-pass-number -Zmir-include-spans=yes "$p"
    echo "accepted ${p##*/}"
done
for p in "$A"/review51-probes/*.rs; do
    stem=$(basename "$p" .rs)
    case "$stem" in
        a05_v1|a09_v1|a11_v1|a41_v1) want=pass;;
        a11_v2|a12_v1|a18_v1) want=E0382;;
        a14_v1|a34_v1) want=E0597;;
        *) exit 2;;
    esac
    if rustc --edition 2024 --crate-type lib --emit metadata --out-dir "$B" -Awarnings "$p" 2>"$B/$stem.err";then
        found=pass
    else
        found=$(grep -oE '^error\[E[0-9]{4}\]' "$B/$stem.err" |cut -c7-11|sort -u)
    fi
    echo "$stem expected $want received $found"
    test "$found" = "$want"
done
