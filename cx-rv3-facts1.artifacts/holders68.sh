#!/bin/bash
# No historical renders or producer census required for this check.
# Record ambiguous displays separately. Do not count them as ordered.
set -euo pipefail
tag=${1:?release}
for pair in "binders68-scan binders68" "local-limit68 local68";do
    read -r tool out <<<"$pair"
    python3 "$A/$tool.py" "$tag" "examples-$tag" "generated-$tag" \
        >"$B/$tag-$out.jsonl" 2>"$B/$tag-$out.log"
    cat "$B/$tag-$out.log"
done

python3 "$A/qualified68-list.py" "$tag" >"$B/$tag-qualified68-cases.jsonl"

python3 "$A/nll65.py" "$tag-binders68.jsonl" "$tag-local68.jsonl" "$tag-qualified68-cases.jsonl" \
    >"$B/$tag-holders68-dumps"
cat "$B/$tag-holders68-dumps"
python3 "$A/binders68-mir.py" "$tag" strict \
    >"$B/$tag-binders68-nll.jsonl" 2>"$B/$tag-binders68-nll.log"
cat "$B/$tag-binders68-nll.log"
python3 "$A/qualified68.py" "$tag" "$tag-qualified68-cases.jsonl" \
    >"$B/$tag-qualified68.jsonl" 2>"$B/$tag-qualified68.log"
cat "$B/$tag-qualified68.log"
python3 "$A/local-limit68-mir.py" "$tag" \
    >"$B/$tag-local68-nll.jsonl" 2>"$B/$tag-local68-nll.log"
cat "$B/$tag-local68-nll.log"
python3 "$A/echo68.py" "$tag" "examples-$tag" "generated-$tag" \
    >"$B/$tag-echo68.jsonl" 2>"$B/$tag-echo68.log"
cat "$B/$tag-echo68.log"
