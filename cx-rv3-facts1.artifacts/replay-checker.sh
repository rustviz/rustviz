#!/bin/bash
# Compile each review's faults into an isolated copy of the current plugin.
set -euo pipefail
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=4
unset AUDIT_REUSE RVM RV3_PREDICATE RV_ATTACHMENT_FAULT RV_ATTACHMENT_CHALLENGE
bash "$A/mutation-pass.sh" attachment
python3 "$A/proof-mutants.py" >"$B/proofs" 2>&1 || { tail -35 "$B/proofs";exit 1; }
python3 "$A/check-review.py" "$B/attachment-cases" "$B/proofs"
# Every link suite includes real positive and adverse readings.
GUARD_READINGS=1 CONDITION_READINGS=1 PASS_READINGS=1 CHECKS=4 python3 "$A/batch-controls.py" final integrated >"$B/integrated-ctls" || {
    awk '$2!=0 {print}' "$B/integrated-ctls"
    exit 1
}
tail -1 "$B/integrated-ctls"
python3 "$A/alternate58.py" final >"$B/integrated-alt"
tail -1 "$B/integrated-alt"
bash "$A/link-controls.sh" final integrated >"$B/integrated-link"
python3 "$A/book-controls.py" final >"$B/book-controls"
tail -1 "$B/book-controls"
python3 "$A/guard61-controls.py" final >"$B/guard-controls"
tail -1 "$B/guard-controls"
python3 "$A/guard61-svg.py" final >"$B/guard-svg"
tail -1 "$B/guard-svg"
for f in guard61-pair-controls guard61-pair-svg guard61-interaction-svg;do
    python3 "$A/$f.py" final >"$B/$f"
    tail -1 "$B/$f"
done
python3 "$A/guard60-check.py" all final examples-final generated-final >"$B/guard-flags" 2>"$B/guard-counts"
cat "$B/guard-counts"
test ! -s "$B/guard-flags"
python3 "$A/order61.py" final examples-final generated-final >"$B/loan-order.jsonl" 2>"$B/loan-order.log"
cat "$B/loan-order.log"
python3 "$A/wordgap61.py" final examples-final generated-final >"$B/word-gaps.jsonl" 2>"$B/word-gaps.log"
cat "$B/word-gaps.log"
