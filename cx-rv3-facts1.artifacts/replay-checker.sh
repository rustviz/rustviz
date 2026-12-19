#!/bin/bash
# Compile each review's faults into an isolated copy of the current plugin.
set -euo pipefail
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=4
unset AUDIT_REUSE RVM RV3_PREDICATE RV_ATTACHMENT_FAULT RV_ATTACHMENT_CHALLENGE
bash "$A/mutation-pass.sh" attachment
python3 "$A/proof-mutants.py" >"$B/proofs" 2>&1 || { tail -35 "$B/proofs";exit 1; }
python3 "$A/check-review.py" "$B/attachment-cases" "$B/proofs"
bash "$A/viewer-tests.sh" final final >"$B/viewer-tests"
cat "$B/viewer-tests"
bash "$A/centres65.sh" final "$B/final" "$B/examples-final" "$B/generated-final"
python3 "$A/centres65-audit.py" final >"$B/final-centres-audit"
cat "$B/final-centres-audit"
node scripts/rv3_dot_centres.mjs rustviz-lib/src/helpers.js "$B/final" "$B/examples-final" "$B/generated-final" \
    >"$B/final-centres-final.jsonl" 2>"$B/final-centres-final.log"
tail -1 "$B/final-centres-final.log"
python3 "$A/interleave-faults.py" final >"$B/final-interleave-faults.log"
cat "$B/final-interleave-faults.log"
# Every link suite includes real positive and adverse readings.
# Record failures and still run the independent scans below. Do not
# declare the checkpoint green unless each suite passed.
control_status=0
RECEIPT_READINGS=1 INTERVAL_READINGS=1 RECEIVER_READINGS=1 GUARD_READINGS=1 CONDITION_READINGS=1 PASS_READINGS=1 CHECKS=4 python3 "$A/batch-controls.py" final integrated >"$B/integrated-ctls" || {
    control_status=$?
    awk '$2!=0 {print}' "$B/integrated-ctls"
}
tail -1 "$B/integrated-ctls"
python3 "$A/alternate58.py" final >"$B/integrated-alt"
tail -1 "$B/integrated-alt"
bash "$A/link-controls.sh" final integrated >"$B/integrated-link" || control_status=1
python3 "$A/book-controls.py" final >"$B/book-controls"
tail -1 "$B/book-controls"
python3 "$A/guard61-controls.py" final >"$B/guard-controls"
tail -1 "$B/guard-controls"
python3 "$A/guard61-svg.py" final >"$B/guard-svg"
tail -1 "$B/guard-svg"
for f in guard61-pair-controls guard61-pair-svg guard61-interaction-svg bound-dots-controls bound-dots-svg \
    phase63-controls phase63-svg phase63-direct-svg phase63-conditions phase63-conditions-svg \
    phase64-controls phase64-mid-svg box64-controls box64-svg \
    interval65-controls interval65-svg relay66-controls relay66-svg \
    replacements66-controls replacements66-svg question66-controls question66-svg \
    operand67-controls operand67-svg binding68-controls binding68-svg \
    qualified68-controls tokens68-controls;do
    python3 "$A/$f.py" final >"$B/$f" || {
        echo "Failed $f" >&2
        control_status=1
    }
    tail -1 "$B/$f"
done
bash "$A/box64-suite.sh" final >"$B/box64-suite.log"
tail -4 "$B/box64-suite.log"
bash "$A/phase64-mir.sh" >"$B/phase64-mir-run"
cat "$B/phase64-mir-run"
bash "$A/phase65-mir.sh" >"$B/phase65-mir-run"
cat "$B/phase65-mir-run"
python3 "$A/overlay65.py" final examples-final generated-final >"$B/overlay65-final.jsonl" 2>"$B/overlay65-final.log"
python3 "$A/nll65.py" overlay65-final.jsonl >"$B/final-recheck-dumps"
python3 "$A/nll65-trace.py" final overlay65-final.jsonl >"$B/final-recheck-nll.jsonl" 2>"$B/final-recheck-nll.log"
python3 "$A/occurrences65.py" final >"$B/final-occurrences.jsonl" 2>"$B/final-occurrences.log"
cat "$B/final-recheck-nll.log" "$B/final-occurrences.log"
bash "$A/ordered66.sh" final
bash "$A/operand67.sh" final
bash "$A/holders68.sh" final
python3 "$A/condition68.py" final >"$B/final-condition68"
tail -1 "$B/final-condition68"
python3 "$A/condition68.py" final svg >"$B/final-condition68-svg"
tail -1 "$B/final-condition68-svg"
bash "$A/array69-replay.sh" final
python3 "$A/guard60-check.py" all final examples-final generated-final >"$B/guard-flags" 2>"$B/guard-counts"
cat "$B/guard-counts"
test ! -s "$B/guard-flags"
python3 "$A/phase63-check.py" final examples-final generated-final >"$B/receiver-flags" 2>"$B/receiver-counts"
cat "$B/receiver-counts"
test ! -s "$B/receiver-flags"
python3 "$A/order61.py" final examples-final generated-final >"$B/loan-order.jsonl" 2>"$B/loan-order.log"
cat "$B/loan-order.log"
bash "$A/order-mir.sh" loan-order.jsonl final
python3 "$A/order-trace.py" loan-order.jsonl final >"$B/loan-order-ledger" 2>"$B/loan-order-check"
cat "$B/loan-order-check"
test "$(wc -l <"$B/loan-order-ledger")" = "$(wc -l <"$B/loan-order.jsonl")"
python3 "$A/wordgap61.py" final examples-final generated-final >"$B/word-gaps.jsonl" 2>"$B/word-gaps.log"
cat "$B/word-gaps.log"
echo "Control status $control_status"
exit "$control_status"
