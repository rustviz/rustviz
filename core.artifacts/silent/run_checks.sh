#!/usr/bin/env bash
set -euo pipefail

if [ $# -lt 1 ]; then
    echo "Usage: $0 <round_name> [--skip-render] [--skip-strict]" >&2
    exit 1
fi

ROUND="$1"
shift
SKIP_RENDER=0
SKIP_STRICT=0
for arg in "$@"; do
    case "$arg" in
        --skip-render) SKIP_RENDER=1 ;;
        --skip-strict) SKIP_STRICT=1 ;;
    esac
done

REPO="/home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1"
RUNDIR="/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10470-g1"
OUT="$RUNDIR/rounds/$ROUND"
RES="$OUT/results"
TC="/home/cyrus/rv/rustup/toolchains/nightly-2026-05-01-x86_64-unknown-linux-gnu"
READERS="/home/cyrus/.local/share/stevedore/machine-20261222/runs/j9432-g1/dirs/task/ref/read-programs"
COMB_SUITE="/home/cyrus/.local/share/stevedore/machine-20261222/runs/j7307-g1/62/full"
PROPS_TOOL="/home/cyrus/.local/share/stevedore/worktrees-20261222/j9687-g1/core.artifacts/properties/run_all.py"
CMP_DIR="/home/cyrus/.local/share/stevedore/worktrees-20261222/j10054-g1/core.artifacts/comparisons"
V5="/home/cyrus/.local/share/stevedore/worktrees-20261222/j7729-g1/core.artifacts/reader-check/v5"

export TC
export STEVEDORE_THREADS=12

mkdir -p "$OUT/bin" "$RES"

if [ "$SKIP_RENDER" -eq 0 ]; then
    echo "=== [1] Build driver ==="
    cargo build -p rustviz-plugin
    cp target/debug/rv-plugin-driver target/debug/cargo-rv-plugin "$OUT/bin/"

    echo "=== [2] Render main, rare, combinations ==="
    python3 core.artifacts/tools/pages.py "$OUT/main" --suite rustviz-plugin/tests \
        --readers "$READERS" --only '^(?!rare/)' --checks --driver "$OUT/bin/rv-plugin-driver" | tee "$RES/draw-main.log"
    python3 core.artifacts/tools/pages.py "$OUT/rare" --suite rustviz-plugin/tests/rare \
        --checks --driver "$OUT/bin/rv-plugin-driver" | tee "$RES/draw-rare.log"
    python3 core.artifacts/tools/pages.py "$OUT/combinations" --suite "$COMB_SUITE" \
        --checks --driver "$OUT/bin/rv-plugin-driver" | tee "$RES/draw-combinations.log" || true
fi

echo "=== [3] Prop A, Prop B & Prop C ==="
python3 core.artifacts/silent/prop_a_silent_marks.py "$OUT" \
    --cache core.artifacts/silent/inside_probe_cache.jsonl \
    --out "$RES/prop_a.json" --jobs 12 | tee "$RES/prop_a.log"
python3 core.artifacts/silent/prop_b_missing_arrows.py "$OUT" \
    --out "$RES/prop_b.json" --jobs 12 | tee "$RES/prop_b.log"
python3 core.artifacts/silent/prop_c_one_loan_one_sentence.py \
    --suite main "$OUT/main" --suite rare "$OUT/rare" --suite combinations "$OUT/combinations" \
    --plant "$OUT/main" --out "$RES/prop_c.json" --jobs 12 | tee "$RES/prop_c.log"

echo "=== [4] Structural properties (run_all.py) ==="
python3 "$PROPS_TOOL" "$OUT/main" --jobs 12 \
    --baseline /home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/results/props/combined.json \
    --save-baseline "$RES/props.json" --out "$RES/props.jsonl" | tee "$RES/props.log"

echo "=== [5] Internal audits (event_coverage, svg_audit, drop_census, drop_paths) ==="
python3 core.artifacts/tools/event_coverage.py "$OUT/main" | tee "$RES/event_coverage.main.log"
python3 core.artifacts/tools/event_coverage.py "$OUT/rare" | tee "$RES/event_coverage.rare.log"
python3 core.artifacts/tools/event_coverage.py "$OUT/combinations" | tee "$RES/event_coverage.combinations.log"
python3 core.artifacts/tools/svg_audit.py "$OUT/main" | tee "$RES/svg_audit.main.log"
python3 core.artifacts/tools/svg_audit.py "$OUT/rare" | tee "$RES/svg_audit.rare.log"
python3 core.artifacts/tools/drop_census.py "$OUT/main" | tee "$RES/drop_census.main.log"
python3 core.artifacts/tools/drop_census.py "$OUT/rare" | tee "$RES/drop_census.rare.log"
python3 core.artifacts/tools/drop_paths.py "$OUT/main" | tee "$RES/drop_paths.main.log"
python3 core.artifacts/tools/drop_paths.py "$OUT/rare" | tee "$RES/drop_paths.rare.log"

echo "=== [6] move_lines.py ==="
python3 "$CMP_DIR/move_lines.py" --main "$OUT/main" --jobs 12 --out "$RES/move-lines.json" | tee "$RES/move_lines.log"

echo "=== [7] Reader check v5 & neighbours_check v5 ==="
python3 -IB "$V5/reader_check.py" "$OUT/main/pages" --sources "$OUT/main/sources.json" -j 12 --summary -o "$RES/reader-main.jsonl" 2>&1 | tee "$RES/reader-main.summary.txt"
python3 -IB "$V5/reader_check.py" "$OUT/rare/pages" --sources "$OUT/rare/sources.json" -j 12 --summary -o "$RES/reader-rare.jsonl" 2>&1 | tee "$RES/reader-rare.summary.txt"
python3 -IB "$V5/reader_check.py" "$OUT/combinations/pages" --sources "$OUT/combinations/sources.json" -j 12 --summary -o "$RES/reader-comb.jsonl" 2>&1 | tee "$RES/reader-comb.summary.txt"
python3 -IB "$V5/neighbours_check.py" "$OUT/main/pages" --sources "$OUT/main/sources.json" -j 12 --summary -o "$RES/neighbours-main.jsonl" 2>&1 | tee "$RES/neighbours-main.summary.txt"
python3 -IB "$V5/neighbours_check.py" "$OUT/rare/pages" --sources "$OUT/rare/sources.json" -j 12 --summary -o "$RES/neighbours-rare.jsonl" 2>&1 | tee "$RES/neighbours-rare.summary.txt"
python3 -IB "$V5/neighbours_check.py" "$OUT/combinations/pages" --sources "$OUT/combinations/sources.json" -j 12 --summary -o "$RES/neighbours-comb.jsonl" 2>&1 | tee "$RES/neighbours-comb.summary.txt"

STRICT_JUDGE="/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/strict"
if [ "$SKIP_STRICT" -eq 0 ]; then
    echo "=== [8] Strict judge pipeline ==="
    export RV_BIN="$OUT/bin"
    export TRUTH_SYSROOT="$TC"
    export LD_LIBRARY_PATH="$TC/lib:${LD_LIBRARY_PATH:-}"
    python3 core.artifacts/tools/translate.py "$OUT/main" | tee "$RES/translate.log"
    rm -rf "$OUT/main/truth-programs"
    (
        cd "$STRICT_JUDGE"
        mapfile -t progs < <(find rustviz-plugin/tests "$READERS" -name "*.rs" ! -path "rustviz-plugin/tests/rare/*" | sort)
        python3 -IB "$REPO/core.artifacts/tools/ask_limit.py" scripts/text_truth.py \
            --pages "$OUT/main/translated" --out "$OUT/main/truth-all.tsv" \
            --jobs 12 "${progs[@]}" > "$OUT/main/truth-all.log" 2>&1 || true
    )
    python3 core.artifacts/tools/strict_counts.py "$OUT/main/truth-all.tsv" | tee "$RES/strict_counts.log"
    python3 core.artifacts/tools/trace_verdicts.py "$OUT/main" "$STRICT_JUDGE" | tee "$RES/trace.log"
    python3 core.artifacts/tools/account_strict.py "$OUT/main" | tee "$RES/account_strict_base.log"
    python3 core.artifacts/tools/account_strict.py "$OUT/main" "$OUT/main" --check-instructions | tee "$RES/account_strict.log"
    python3 core.artifacts/judge/rejudge.py "$OUT/main" 9 | tee "$RES/rejudge9.log"
    python3 "$CMP_DIR/strict_judge.py" --main "$OUT/main" --jobs 12 --out "$RES/strict-judge.json" | tee "$RES/strict_judge.log"
fi

echo "=== ALL CHECKS COMPLETE for $ROUND ==="
