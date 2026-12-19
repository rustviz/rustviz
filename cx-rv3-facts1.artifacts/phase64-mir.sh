#!/bin/bash
set -euo pipefail
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
B="$RUNDIR/big"
A="$PWD/cx-rv3-facts1.artifacts"
out="$B/phase64-mir"
mkdir -p "$out"
rustc -Vv >"$out/toolchain"
: >"$out/sources.log"
for file in "$A"/box64/*.rs rustviz-plugin/tests/{box_zst_drop_1608,nrfix2_twophase_repoint,p4_reference_segments,rv3_owner_lines_1852,box_contents_maybe_moved_join_921,box_payload_whole_move_898,vfix14c_nc14_expr_tree_eval,crfix2_twophase_multirow,known_bugs/1717_two_phase_multiline,reference_two_phase_reservation_1861,rv3_facts_review_1833,rv3_issues/1621_two_phase_push_len_b,rv3_issues/1717_two_phase_multiline_remove}.rs; do
    rustc --crate-type lib --edition 2024 --emit mir -Awarnings --out-dir "$out" \
        -Zdump-mir-dir="$out" '-Zdump-mir=renumber|nll|ElaborateDrops' -Zdump-mir-exclude-pass-number \
        -Zmir-include-spans=yes "$file"
    sha256sum "$file" >>"$out/sources.log"
done
# Instrument only Drop, append size assertions and exercise both branches
# of the original functions. The unedited bodies above supply the MIR.
sed '/^fn main()/,$d;s/fn drop(\&mut self) {}/fn drop(\&mut self) { DROPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }/' \
    rustviz-plugin/tests/box_zst_drop_1608.rs >"$out/observe.rs"
cat >>"$out/observe.rs" <<'RS'
use std::sync::atomic::{AtomicUsize,Ordering};
static DROPS: AtomicUsize = AtomicUsize::new(0);
fn count() -> usize {DROPS.load(Ordering::Relaxed)}
fn main() {
    use std::mem::size_of;
    println!("payload bytes Token {} pair {} zero-array {} String {}", size_of::<Token>(), size_of::<(Token,())>(), size_of::<[String;0]>(), size_of::<String>());
    assert_eq!(size_of::<Token>(), 0);
    assert_eq!(size_of::<(Token,())>(), 0);
    assert_eq!(size_of::<[String;0]>(), 0);
    assert!(size_of::<String>() > 0);
    for c in [true,false] {
        let before = count();
        run(c);
        assert_eq!(count()-before, 1);
        println!("run {c} {}",count()-before);
        for arg in [Some(()),None] {
            let before = count();
            assert_eq!(propagate(c, arg),arg);
            assert_eq!(count()-before, 1);
            println!("propagate {c} {arg:?} {}",count()-before);
        }
    }
    let before = count();
    replace();
    assert_eq!(count()-before, 2);
    println!("replace {}",count()-before);
}
RS
rustc -A warnings --edition 2024 "$out/observe.rs" -o "$TMPDIR/box64-drop-run"
"$TMPDIR/box64-drop-run" >"$out/drop-counts.txt"
cat "$out/drop-counts.txt"
tar -C "$out" -czf "$B/phase64-mir.tar.gz" --exclude='*.dot' .
