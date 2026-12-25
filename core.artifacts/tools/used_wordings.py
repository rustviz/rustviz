"""Which wordings can a reader find in an actual SVG?

Usage: python3 -IB used_wordings.py TARGET ROUND [ROUND ...]
Run without --require to measure a baseline. With --require, every
approved wording must appear at least once on a fixture. Count all
individual reasons of combined dots, never just the first sentence.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, re, os, sys

here = Path(__file__).resolve().parents[1]
if not (here / "reader-check").exists():
    here = Path("core.artifacts").resolve()
current = os.environ.get("RV_READER_110")
if current:
    sys.path.insert(0, str(Path(__file__).parent))
    from reader_current import current as updated

    active = Path(os.environ["RV_READER_72"])
    assert (active / "reader_check.py").read_bytes() == updated(
        (here / "reader-check/reader_check.py").read_bytes()
    )
    sys.path.insert(0, str(active))
else:
    sys.path.insert(0, str(here / "reader-check/v4"))
import reader_check as reader


def templates():
    doc = here.parent / "rustviz-plugin/words"
    approved = [
        s[2:]
        for s in (doc / "wordings.md").read_text().split("## Rules")[0].splitlines()
        if s.startswith("- ")
    ]
    keys = re.findall(
        r'^ +(\d+) (\w+) "(.+)"', (doc / "src/wording.rs").read_text(), re.M
    )
    assert approved == [t for k, n, t in keys]
    found = Counter()
    words = {}
    for k, n, t in keys:
        found[k] += 1
        words[k + "." + str(found[k])] = dict(form=n, template=t)
    assert set(words) == {k for k, _ in reader.WORDING_SPECS}
    return words


def page(path):
    name = path.name[:-8]
    svg = json.load(gzip.open(path))["timeline_panel"]
    page = reader.parse_page(name, svg)
    answers = Counter()
    examples = {}
    extra = []
    for m in page.marks:
        if not m.tooltip:
            continue
        items, tail = reader.parse_tooltip(m.tooltip, m.kind)
        if tail:
            extra.append((m.rv_id, tail))
        for item in items:
            if item.wid in ("hdr_bare", "sign"):
                continue
            key = item.form if current else item.wid
            answers[key] += 1
            example = (name, m.line, m.rv_id, item.text)
            if not key in examples or len(str(example)) < len(str(examples[key])):
                examples[key] = example
    return name, answers, examples, extra


def run(out, roots):
    words = templates()
    hits = Counter()
    progs = Counter()
    counts = Counter()
    other = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for root in roots:
            pages = sorted((root / "pages").glob("*.json.gz"))
            assert pages
            counts[root.name] = len(pages)
            for name, nums, e, extra in pool.map(page, pages, chunksize=10):
                if extra:
                    other[root.name + "/" + name] = extra
                hits.update(nums)
                progs.update(nums.keys())
                for label, case in e.items():
                    x = words[label]
                    if "example" not in x or len(str(case)) < len(str(x["example"])):
                        x.update(sample=root.name, example=case)
    for label, x in words.items():
        x.update(occurrences=hits[label], programs=progs[label])
    extra = sorted(set(words) - hits.keys())
    out.mkdir(exist_ok=True, parents=True)
    data = dict(inputs=counts, wordings=words, missing=extra, unparsed=other)
    (out / "wordings-on-svg.json").write_text(
        json.dumps(data, indent=2, ensure_ascii=False) + "\n"
    )
    print(
        dict(counts),
        "seen",
        len(hits),
        "of",
        len(words),
        "missing",
        extra,
        "unparsed programs",
        len(other),
    )
    return extra


if __name__ == "__main__":
    require = "--require" in sys.argv[1:]
    paths = [Path(x) for x in sys.argv[2:] if x != "--require"]
    missing = run(Path(sys.argv[1]), paths)
    if require:
        assert not missing, missing
