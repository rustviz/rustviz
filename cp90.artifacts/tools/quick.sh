#!/bin/sh
# quick.sh TAG BASE [N] : one step, about 30 s. Builds; draws each program once (fast.py): the 100 read programs, set d
# (fresh8), Book + learner, the other unseen sets, into $S/{set,d,book,fresh}TAG and as pages for the truth check, which then
# runs on all of them ($S/check/TAG.tsv, .cause). Counts the forms of the 100, shows what differs from BASE (N lines a set)
# and what is contradicted only now. One request to steve around all of it. (S: a scratch folder.) NOBUILD=1: as it is built.
cd "$(dirname "$0")/../.." || exit 1
mkdir -p "$S/check"
tr ' ' '\n' < cp90.artifacts/set100.txt | grep . > "$S/set.list"; cat cp90.artifacts/book.txt cp90.artifacts/learner.txt | tr ' ' '\n' | grep . > "$S/book.list"
ls cp90.artifacts/fresh[3-79]*/*.rs cp90.artifacts/causes/*.rs 2>/dev/null > "$S/fresh.list"; ls cp90.artifacts/fresh8/*.rs > "$S/d.list"
cat "$S/set.list" "$S/book.list" "$S/fresh.list" "$S/d.list" | sort -u > "$S/check/all.list"
export S CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 TAG="$1" PAGES="$S/pages$1"
steve build --cpu 10 --mem 4 -- sh -c '
  [ -n "$NOBUILD" ] || cargo build --locked -p rustviz-plugin --message-format short > "$S/build-$TAG.log" 2>&1; ok=$?
  [ -n "$NOBUILD" ] || grep -E "error|account/.*(unused|never)" "$S/build-$TAG.log"; [ $ok = 0 ] || exit 1
  mkdir -p "$S/bin-$TAG"; cp target/debug/cargo-rv-plugin target/debug/rv-plugin-driver "$S/bin-$TAG/"
  python3 cp90.artifacts/tools/fast.py "$S/bin-$TAG" "$S/set$TAG=$S/set.list" "$S/d$TAG=$S/d.list" "$S/book$TAG=$S/book.list" "$S/fresh$TAG=$S/fresh.list"
  xargs python3 scripts/text_truth.py --jobs 10 --pages "$PAGES" --out "$S/check/$TAG.tsv" < "$S/check/all.list" > "$S/check/$TAG.log" 2>&1; true' || exit 1
python3 cp90.artifacts/tools/forms.py "$S/set$1" > "$S/forms-$1.txt"; head -1 "$S/forms-$1.txt"
grep -l "^warning" "$S/set$1"/*.txt "$S/d$1"/*.txt "$S/book$1"/*.txt "$S/fresh$1"/*.txt | sed 's/^/a mark without a text: /'
for k in set d book fresh; do echo "== $k"; python3 cp90.artifacts/tools/diffs.py "$S/$k$2" "$S/$k$1" "${3:-40}"; done
echo "== check"; python3 cp90.artifacts/tools/bycause.py "$S/check/$1.tsv" 4 > "$S/check/$1.cause"; head -1 "$S/check/$1.cause"; python3 cp90.artifacts/tools/newin.py "$S/check/$2.tsv" "$S/check/$1.tsv" 6
