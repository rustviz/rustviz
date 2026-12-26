"""Apply pages.rs's 45-word check to every header and group by typed inputs."""

from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from xml.etree.ElementTree import fromstring
import json, gzip, os, sys


def reason(c):
    key, fields = next(iter(c["claim"].items()))
    if key == "Declared":
        rule = fields["rule"]
        return rule if isinstance(rule, str) else next(iter(rule))
    return key


def read(path):
    page = json.load(gzip.open(path))
    result = []
    if not page.get("timeline_panel"):
        return result
    for node in fromstring(page["timeline_panel"]).iter():
        if node.get("data-rv-kind") != "header":
            continue
        text = node.get("data-tooltip-text", "")
        mid = node.get("data-rv-id")
        words = len(text.split("<br>")[0].split())
        claims = page["claims"].get(mid, [])
        group = " ".join(reason(c) for c in claims)
        result.append((words, group, mid, text))
    return result


def measure(root):
    sources = json.load(open(root / "sources.json"))
    stats = Counter()
    all_groups, counts, examples = Counter(), Counter(), {}
    cases = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        files = (root / "pages" / (k + ".json.gz") for k in sources)
        for key, records in zip(sources, pool.map(read, files, chunksize=6)):
            stats["pages"] += 1
            stats["headers"] += len(records)
            crossed = False
            for words, group, mid, text in records:
                all_groups[group] += 1
                if words <= 45:
                    continue
                crossed = True
                counts[group] += 1
                stats["headers over 45"] += 1
                examples[group] = max(examples.get(group, []), [words, key, mid, text])
                cases.append([key, mid, words])
            stats["pages affected"] += crossed
    result = dict(stats=stats, groups=all_groups, long=counts, examples=examples)
    (root / "header-lengths.json").write_text(
        json.dumps(result, indent=1, ensure_ascii=False, sort_keys=True) + "\n"
    )
    (root / "header-long.json").write_text(json.dumps(cases, ensure_ascii=False) + "\n")
    print(root.name, stats, counts.most_common(6), flush=True)


if __name__ == "__main__":
    for arg in sys.argv[1:]:
        measure(Path(arg))
