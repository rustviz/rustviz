#!/bin/sh
# gaps.sh PAGES OUT : draws the programs whose page warns once more, and lists their marks without a text by kind.
cd "$(dirname "$0")/../.." || exit 1
mkdir -p "$2"
for w in $(grep -l "^warning" "$1"/*.txt); do n=$(basename "$w" .txt); find rustviz-plugin/tests cp90.artifacts -name "$n.rs" | head -1; done > "$2/list"
RV3_ACCOUNT=1 RV3_ACCOUNT_WHY=1 KEEP_ERR=1 xargs python3 cp90.artifacts/tools/render.py "$2" < "$2/list" | tail -1
python3 cp90.artifacts/tools/silent.py "$2"
