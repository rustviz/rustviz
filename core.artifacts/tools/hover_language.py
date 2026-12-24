"""Parse all non-empty hover attributes, regardless of tag, kind or id.
Use the frozen independent reader's grammar without its special treatment
of headers and frames. A well-formed text must also have a typed origin.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree
import gzip, sys, os, json, importlib.util, re

reader = Path(__file__).resolve().parents[1] / "reader-check/reader_check.py"
if "RV_READER_72" in os.environ:
    sys.path.insert(0, str(Path(__file__).parent))
    from reader_current import current

    active = Path(os.environ["RV_READER_72"]) / "reader_check.py"
    assert active.read_bytes() == current(reader.read_bytes())
    reader = active
spec = importlib.util.spec_from_file_location("reader_check", reader)
parse = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = parse
spec.loader.exec_module(parse)


def one(p):
    q = json.load(gzip.open(p))
    cases = []
    stats = Counter()
    for area in ("timeline_panel", "code_panel"):
        root = ElementTree.fromstring(q[area])
        for el in root.iter():
            if "data-rv-hover" in el.attrib:
                stats["unresolved slot"] += 1
                cases.append([el.tag, "unresolved slot"])
            if el.tag.rpartition("}")[2] == "title" or "aria-label" in el.attrib:
                stats["separate title or aria label"] += 1
                cases.append([el.tag, el.get("aria-label", el.text)])
            s = el.get("data-tooltip-text", "")
            if ("tooltip-trigger" in el.get("class", "").split()) != bool(s):
                stats["trigger mismatch"] += 1
                cases.append([el.tag, "trigger mismatch", el.get("data-rv-id")])
            if not s:
                continue
            mid = el.get("data-rv-id", "")
            kind = el.get("data-rv-kind", "none")
            origin = q["claims"].get(mid, q["claims"].get(mid.rpartition("/")[0]))
            parsed, left = parse.parse_tooltip(s, "all")
            n = len(origin) if origin else 0
            why = []
            if not n:
                why.append("no caption")
            if not parsed or left:
                why.append("unparsed")
            if len(parsed) != n:
                why.append("length mismatch")
            if why:
                for w in why:
                    stats[w + " " + kind] += 1
                cases.append((mid, kind, why, s, left, n, len(parsed)))
            else:
                stats["parsed with caption"] += 1
                stats["sentences"] += n
                if not parse.parse_tooltip(
                    s + " This text is outside the list.", "all"
                )[1]:
                    raise AssertionError((p, mid, s))
                stats["rejected extra prose"] += 1
            stats["hovers"] += 1
    return stats, cases


if __name__ == "__main__":
    root = Path(sys.argv[1])
    paths = sorted((root / "pages").glob("*.json.gz"))
    assert len(parse.COMPILED_WORDINGS) == 77, len(parse.COMPILED_WORDINGS)
    cases = {}
    counts = Counter()
    files = Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for p, (k, issues) in zip(
            paths, pool.map(one, paths, chunksize=6), strict=True
        ):
            counts.update(k)
            files.update(k.keys())
            if issues:
                cases[p.name[:-8]] = issues
    summary = {k: [n, files[k]] for k, n in counts.items()}
    print(root.name, "all hovers / programs", summary, flush=True)
    (root / "hover-language.json").write_text(json.dumps(summary, indent=2) + "\n")
    (root / "hover-language.json.gz").write_bytes(
        gzip.compress(json.dumps(cases, ensure_ascii=False).encode(), mtime=0)
    )
    if cases:
        raise SystemExit("unapproved hover, missing caption or stray trigger")
