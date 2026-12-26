"""Follow every published hover item back to its exact caption and source ranges.

Run with a pages.py --checks directory. The visible pieces are checked per
item, even if an incorrect permutation would keep the mark's full set.
This verifies the links for a separate check against rustc. It does not
assume that the causes themselves are true or complete.
"""
import gzip, html, json, os, sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring

sys.path.insert(0, str(Path(__file__).parent))
from source_pieces import numbered_lines, selection


def partition(groups, n):
    return all(groups) and [i for group in groups for i in group] == list(range(n))


def flat(items):
    """The plain text and the item view must tell the same story."""
    parts = []
    prior = None
    for b in items:
        header = b.get("heading")
        text = b["text"]
        if parts:
            parts.append("; " if header and prior == header else ". ")
        if header:
            if prior != header:
                parts.append(header + ", ")
            if text.startswith(("The ", "This ", "If ", "Its ", "Until ", "What ",
                                "An element ", "A slice ", "A temporary ", "One of ")):
                text = text[0].lower() + text[1:]
            if len(text.split(". ")) > 1:
                text = text.replace(". ", "; ").replace("; The ", "; the ").replace("; If ", "; if ").replace("; Its ", "; its ")
        parts.append(text.removesuffix("."))
        prior = header
    return "".join(parts) + "."


def audit(job):
    path, src = job
    stats = Counter(pages=1)
    errors = []
    def report(key, mid, detail):
        stats["error " + key] += 1
        errors.append((path.name[:-8], mid, key, detail))

    page = json.load(gzip.open(path))
    c = page["checks"]
    by_id = dict(c["marks"]["elements"])
    marks = c["marks"]["list"]
    expected = selection(src, dict(numbered_lines(page["code_panel"])), report, stats)
    hover = defaultdict(list)
    for node in fromstring(page["timeline_panel"]).iter():
        mid = node.get("data-rv-id")
        details = node.get("data-rv-details")
        text = node.get("data-tooltip-text")
        flag = "tooltip-trigger" in node.get("class", "").split()
        if bool(details) or bool(text) or flag:
            if not (mid in by_id and text and details and flag):
                report("missing part of trigger", mid, [text, details, flag])
            else:
                hover[mid].append((html.unescape(text.replace("&nbsp;", " ")), json.loads(details)))
    used = set()
    for mid, i in by_id.items():
        mark = marks[i]
        claims = page["claims"][mid]
        parts = mark["reason"]["parts"]
        links = c["steps"].get(str(i), [])
        if len(links) != len(claims):
            report("missing steps", mid, [claims, links])
            continue
        if not claims:
            stats["silent"] += 1
            if hover[mid]:
                report("unexplained", mid, hover[mid])
            continue
        if len(hover[mid]) != 1:
            report("trigger multiplicity", mid, len(hover[mid]))
            continue
        text, details = hover[mid][0]
        items = details["items"]
        pieces = [tuple(map(tuple, group)) for group in details["pieces"]]
        per_step = []
        for j, causes in enumerate(links):
            if not causes or len({tuple(x) for x in causes}) != len(causes):
                report("missing or repeated reason", mid, [j, causes])
            inputs = []
            for part, cause in causes:
                evidence = parts[part][1]
                reason = evidence["causes"][cause]
                if reason["fact"] in evidence.get("omitted", []):
                    report("omitted reason", mid, [j, reason])
                inputs.append(reason)
            per_step.append(inputs)

        def check_pieces(item, spans):
            wanted = {expected(span) for span in spans if span} - {()}
            indices = item["pieces"]
            found = {pieces[j-1] for j in indices if 1 <= j <= len(pieces)}
            if not wanted or found != wanted or len(found) != len(indices):
                report("pieces", mid, [item, list(wanted), list(found)])
            elif len(pieces) > 1:
                # Swap one index for a different one or duplicate an existing one.
                alternative = indices.copy()
                alternative[0] = alternative[0] % len(pieces) + 1
                changed = {pieces[j-1] for j in alternative}
                assert wanted != changed or len(changed) != len(alternative)
                stats["refused changed piece"] += 1

        stats["triggers"] += 1
        if set(i for b in items for i in b["pieces"]) != set(range(1, len(pieces)+1)):
            report("unused pieces", mid, details)
        if mark["kind"] in ("Call", "Function"):
            signs = {}
            for s in sorted((r["sign"] for row in per_step for r in row if r.get("sign")),
                            key=lambda s: s.get("token") or []):
                signs.setdefault(s["name"], []).append(s["token"])
            if [item["text"] for item in items] != list(signs) or "\n".join(signs) != text:
                report("signs", mid, [text, list(signs)])
            for item in items:
                check_pieces(item, signs.get(item["text"], []))
            stats["signs"] += 1
            stats["sign names"] += len(items)
            continue
        groups = c["bullets"].get(str(i), [])
        used.add(str(i))
        if not partition(groups, len(claims)) or len(items) != len(groups):
            report("partition", mid, [groups, len(claims), len(items)])
            continue
        if text != flat(items):
            report("plain words", mid, [text, flat(items), items])
        stats["captions"] += 1
        stats["items"] += len(items)
        stats["sentences"] += len(claims)
        stats["inputs"] += sum(map(len, links))
        for group, item in zip(groups, items):
            if any(claims[j].get("when") != item.get("heading") for j in group):
                report("heading", mid, [item, group, claims])
            check_pieces(item, [r.get("piece") for r in per_step[group[0]]])
            for j in group[1:]:
                stats["joined conclusions"] += 1
                if not any(a in links[j] for a in links[group[0]]):
                    report("unrelated conclusion", mid, [group, links])
        for name, changed in (("missing", groups[1:]), ("twice", groups[:1]+groups)):
            assert not partition(changed, len(claims))
            stats["refused " + name] += 1
        if len(items) > 1:
            assert not partition(groups[1:] + groups[:1], len(claims))
            stats["refused rotated items"] += 1
    for orphan in c["bullets"].keys() - used:
        report("unused links", orphan, c["bullets"][orphan])
    return stats, errors


def run(root):
    paths = json.loads((root/"sources.json").read_text())
    counts = Counter()
    problems = []
    jobs = [(root/"pages"/(k+".json.gz"), v) for k,v in sorted(paths.items())]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for stats, errors in pool.map(audit, jobs, chunksize=5):
            counts.update(stats)
            problems.extend(errors)
    with gzip.GzipFile(root/"hover-links.json.gz", "wb", mtime=0) as f:
        f.write(json.dumps(problems, ensure_ascii=False).encode())
    counts["errors"] = len(problems)
    (root/"hover-links.json").write_text(json.dumps(counts, sort_keys=True, indent=2)+"\n")
    print(counts)
    return not jobs or bool(problems)


if __name__ == "__main__":
    sys.exit(run(Path(sys.argv[1])))
