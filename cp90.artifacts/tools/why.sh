#!/bin/sh
# why.sh BIN program.rs PATTERN [N] : what the account says of itself (RV3_ACCOUNT_WHY=1) while it draws one program. S: a scratch folder.
mkdir -p "$S/why"; echo "$2" > "$S/why.list"
RV3_ACCOUNT_WHY=1 KEEP_ERR=1 python3 cp90.artifacts/tools/fast.py "$1" "$S/why=$S/why.list"
grep -E "$3" "$S/why/$(basename "$2" .rs).err" | cut -c1-400 | sort | uniq -c | head -"${4:-30}"
