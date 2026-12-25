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


def sign_problems(mark, el, parsed, lines):
    # Compare a sign with both its typed reason and the indicated glyphs
    # in the code panel. Don't use the words on a neighbouring dot.
    details = json.loads(el.get("data-rv-details", "{}"))
    names = [i["text"] for i in details.get("items", [])]
    issues = []
    signs = [
        r["sign"]
        for _, m in mark["reason"]["parts"]
        for r in m["causes"]
        if r.get("sign")
    ]
    if (
        not names
        or any(i.wid != "sign" for i in parsed)
        or [i.text for i in parsed] != names
    ):
        issues.append("sign text")
    if {s["name"] for s in signs} != set(names) or any(not s["token"] for s in signs):
        issues.append("sign origin")
    for item in details.get("items", []):
        name = item["text"]
        if not item.get("pieces"):
            issues.append("no token")
        for i in item.get("pieces", []):
            selected = [
                lines[n][a * 2 : b * 2].decode("utf-16-le")
                for n, a, b in details["pieces"][i - 1]
            ]
            token = "".join(selected)
            if not token or not (
                token == name
                or (name == "[]" and token.startswith("[") and token.endswith("]"))
                or (name == ".await" and token == "await")
                or (
                    name == "the call"
                    and re.fullmatch(r'(?:(?:b|c)?r#*".*"#*|(?:b|c)?".*")', token)
                )
            ):
                issues.append("sign spelling")
    return len(names), issues


def one(p):
    q = json.load(gzip.open(p))
    cases = []
    stats = Counter()
    signs = bool(os.environ.get("RV_READER_SIGNS"))
    if signs:
        marks = q["checks"]["marks"]
        index = dict(marks["elements"])
        lines = {}
        for tag in ElementTree.fromstring(q["code_panel"]).iter():
            if tag.get("data-rv-kind") == "code_line":
                start = len(tag.text or "") + len("".join(next(iter(tag)).itertext()))
                lines[int(tag.get("data-rv-line"))] = "".join(tag.itertext())[
                    start:
                ].encode("utf-16-le")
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
            sign = signs and kind in ("call", "fn")
            group = kind if sign else "all"
            parsed, left = parse.parse_tooltip(s, group)
            n = len(origin) if origin else 0
            why = []
            if not n:
                why.append("no caption")
            if sign:
                n, bad = sign_problems(marks["list"][index[mid]], el, parsed, lines)
                why.extend(bad)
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
                stats["sign names" if sign else "sentences"] += n
                if not parse.parse_tooltip(
                    s + " This text is outside the list.", group
                )[1]:
                    raise AssertionError((p, mid, s))
                stats["rejected extra prose"] += 1
            stats["hovers"] += 1
    return stats, cases


if __name__ == "__main__":
    root = Path(sys.argv[1])
    paths = sorted((root / "pages").glob("*.json.gz"))
    assert len(parse.COMPILED_WORDINGS) == (
        93 if os.environ.get("RV_READER_110") else 77
    ), len(parse.COMPILED_WORDINGS)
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
