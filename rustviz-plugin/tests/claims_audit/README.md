# Reproduce the B2 claims audit

Use Python 3 and run from the workspace root. Set TMPDIR to a private scratch directory with space for the compressed renders and Cargo projects. Use three installation prefixes containing bin/cargo-rv-plugin and bin/rv-plugin-driver. REF is intR60 (8ae6ec0a0f), BASE is B1 (cb78f17f9e), and NEW is the candidate.

```bash
export RUSTUP_TOOLCHAIN=nightly-2026-05-01
D=rustviz-plugin/tests/claims_audit
W=$(mktemp -d)
O=$W/out
mkdir -p "$O"
NEW=$W/install
cargo install --locked --path rustviz-plugin --root "$NEW"
nice -n 10 python3 "$D/render.py" "$REF"  "$W/ref" off
nice -n 10 python3 "$D/render.py" "$REF"  "$W/refc" contract
nice -n 10 python3 "$D/render.py" "$BASE" "$W/base" contract
nice -n 10 python3 "$D/render.py" "$NEW"  "$W/off" off
nice -n 10 python3 "$D/render.py" "$NEW"  "$W/new" contract
python3 "$D/compare.py" "$W" "$O"
python3 "$D/audit.py" "$W" "$O"
python3 "$D/mir.py" "$O"
python3 "$D/fresh.py" "$O"
python3 "$D/mir.py" "$O" $(python3 -c 'import json,sys;print(*sorted({r[0] for r in json.load(open(sys.argv[1]))}))' "$O/fresh.json")
bash "$D/mutations.sh"
```

The renderer runs eight independent Cargo projects at a time. It accepts optional fixture paths relative to rustviz-plugin/tests after the mode. The full comparison uses root and one-level-deep Rust fixtures. It records failures separately, checks paired exit status and last stderr line and compares both panel strings byte for byte. Only the candidate contract string loses the data-rv-claim attribute for comparison. Digest columns are reference, original candidate and normalized candidate.

The JSONL ledgers contain fixture, visible title and bound record. Offsets index UTF-8 bytes. Counts group by template and fixture. Physical keys add panel, ordinal and clause index. Logical keys add body and sorted mark identities, falling back to the target when the mark list is empty. Different verdicts within a key give one discordant key. Transition tables show old class, new class and key count. A change of verdict is a screening result and requires review against the source and MIR.

The sample files contain fixture, title ordinal, visible title and a representative claim. The main sample takes up to 30 distinct remaining Owns contradictions and every remaining LastUse contradiction. The prior sample uses a separate draw from B1. The fresh sample uses changed physical occurrences. The MIR dumper uses the same nightly and preserves NLL dumps. Classification is manual.

The negative controls in claims/tests/differential/mutations.rs each corrupt one input or verdict and require a particular assertion. For the separate trace differential, run the following loop or run its eight iterations concurrently.

```bash
for i in {0..7}; do
  RV3_CLAIMS_SHARD=$i/8 nice -n 10 cargo test --release --locked -p rustviz-plugin --lib \
    claims::tests::differential::corpus -- --ignored --nocapture || exit 1
done
```

For the separate B1 comparison, run `python3 "$D/changes.py" "$W" "$O"`. It compares contract panels with claim attributes stripped on both sides, counts blank tooltip attributes and indexes selected sidecar changes per program. An occurrence difference can result from moving an id to its own unranged record.
