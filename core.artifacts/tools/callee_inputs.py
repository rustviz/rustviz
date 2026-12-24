"""Enumerate method names flagged by the reader before choosing any words."""

from collections import Counter
import json, re, gzip, sys
from pathlib import Path

base, target = map(Path, sys.argv[1:])
files = json.loads((base / "sources.json").read_text())
names = []
counts = Counter()
programs = {}
for f in map(json.loads, (base / "reader-findings.jsonl").open()):
    if f["rule"] != "source_compiler_method_name":
        continue
    method = re.search("trait function '([^']+)'", f["why"])[1]
    counts[method] += 1
    tag = f["program"]
    if tag not in programs:
        programs[tag] = Path(files[tag]).read_text()
    names.append(dict(method=method, **f))

cases = [
    (
        "A coercion with no method call",
        "inline__visible_receivers_deref_converts_the_format_result_to_str",
    ),
    ("An immutable receiver", "no_drop_iter"),
    ("An immutable receiver in a chain", "book__m_12_method_chain_trim_len"),
    (
        "A mutable receiver",
        "inline__iterator_holders_continuation_use_of_fresh_local_2",
    ),
    (
        "A guard used as a receiver",
        "inline__brief_conditions_borrowed_referent_still_accepts_refcell_borrow_mut",
    ),
    ("An explicit star for comparison", "book__x05_refcell_deref_assign"),
    ("An explicit closure call", "book__c13_03_fnmut_counter"),
]
target.mkdir(exist_ok=True, parents=True)
(target / "names.json.gz").write_bytes(
    gzip.compress(
        json.dumps(
            dict(counts=counts, programs=programs, findings=names), ensure_ascii=False
        ).encode(),
        mtime=0,
    )
)
out = [
    "# Names with no written operation of their own",
    "",
    f"The 37-rule reader on {base.name} reports {len(names):,} method names in {len(programs):,} programs. {counts['deref']:,} are `deref` and {counts['deref_mut']:,} are `deref_mut`. These include explicit stars. No new name has been chosen for the automatic operations.",
    "",
    "**Which wording should the page use when there is no written operation at all?** The first case has a coercion. The next four have a receiver adjustment. An adjustment can create a different reference from the one a method returns. The two events need to keep their evidence separate.",
    "",
    "## Findings by method",
    "",
    "| Compiler name | Findings |",
    "|---|---:|",
] + [f"| `{k}` | {v} |" for k, v in counts.most_common()]
for heading, key in cases:
    out += [
        "",
        "## " + heading,
        "",
        f"`{key}`",
        "",
        "```rust",
        programs[key].rstrip(),
        "```",
        "",
    ]
    for f in names:
        if f["program"] == key:
            out.append(f"- L{f['line']} at `{f['mark']}` — {f['sentence']}")
(target / "automatic.md").write_text("\n".join(out) + "\n")
