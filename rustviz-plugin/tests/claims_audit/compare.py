"""compare.py WORK OUTPUT. Byte comparisons on the raw decoded JSON panel strings."""
from collections import Counter
from hashlib import sha256
import gzip
import json
from pathlib import Path
import re
import sys
import zlib

work, out = map(Path, sys.argv[1:])
paths = sorted(p.relative_to("rustviz-plugin/tests") for pattern in ("*.rs", "*/*.rs")
               for p in Path("rustviz-plugin/tests").glob(pattern))
failed = False
for a, b in [("ref", "off"), ("refc", "new")]:
    stats = Counter()
    with gzip.open(out / (b + ".tsv.gz"), "wt") as ledger, (out / (b + "-attributes.txt")).open("w") as changed:
        for path in paths:
            l, r = [json.loads(zlib.decompress((work / d / path.with_suffix(".z")).read_bytes())) for d in (a, b)]
            if "error" in l or "error" in r:
                print(path, l.get("error"), r.get("error"))
                assert l == r
                stats["failed_pairs"] += 1
                continue
            stats["programs"] += 1
            stats["book"] += path.parts[0] == "book"
            for key in ("code_panel", "timeline_panel"):
                clean = re.sub(' data-rv-claim="[^"]*"', '', r[key]) if b == "new" else r[key]
                if r[key] != clean:
                    print(path, key, file=changed)
                    stats["attribute_changes"] += 1
                print(path, key, *(sha256(x.encode()).hexdigest() for x in (l[key], r[key], clean)), sep="\t", file=ledger)
                if clean != l[key]:
                    print("mismatch", path, key)
                    failed = True
                else:
                    stats["equal_" + key] += 1
    print(a, b, len(paths), stats)
assert not failed
