"""Compare rustc cause labels, the declaration, typed gap and rendered words.
The location of the inserted use is usually *not* the location of the move.
Keep every unmatched label and every use that failed at a different spot.
"""

from multiprocessing import get_context
from concurrent.futures import ProcessPoolExecutor
from collections import Counter, defaultdict
from pathlib import Path
from xml.etree import ElementTree
import re, json, sys, os, gzip, html, importlib.util

run, page, anchors, journal = map(Path, sys.argv[1:])
spec = importlib.util.spec_from_file_location(
    "states", Path(__file__).with_name("silent_states.py")
)
states = importlib.util.module_from_spec(spec)
spec.loader.exec_module(states)
sources = {
    Path(path).resolve(): k
    for k, path in json.loads((page / "sources.json").read_bytes()).items()
}
previous = "previous iteration"
cause = re.compile(r"\bmoved (?:here|into closure here|due to )")
claim_numbers = re.compile(r"\bmoved on (L\d+(?:, L\d+)*(?: or L\d+)?)")


def panels(f):
    key = sources.get(Path(f).resolve())
    index = defaultdict(list)
    if key is None:
        return index, {}
    q = json.load(gzip.open(page / "pages" / (key + ".json.gz")))
    d = q["checks"]
    raw = {x["body"]: x for x in d["rustc"]}
    marks = d["marks"]
    ids = dict(marks["elements"])
    for el in ElementTree.fromstring(q["timeline_panel"]).iter():
        mid = el.get("data-rv-id")
        if mid not in ids:
            continue
        m = marks["list"][ids[mid]]
        if "Line" not in m["kind"]:
            continue
        col = m["on"]["Column"]
        b = raw[m["body"]]
        a, z = m["rows"]
        for c in q["claims"].get(mid, []):
            record = c["claim"]
            if record == "OtherPathBeside":
                continue
            tip = html.unescape(el.get("data-tooltip-text", ""))
            rows = set()
            for place in col["places"]:
                v = b["vars"][place["local"]]
                for n in v.get("names", []):
                    if (
                        n["place"]["local"] == place["local"]
                        and place["projection"][: len(n["place"]["projection"])]
                        == n["place"]["projection"]
                        and n.get("source")
                    ):
                        rows.add(n["source"]["line"])
            # The inspector and renderer expose the same original
            # slot and point. A shadowed name is printed with a suffix
            # only by the latter and cannot identify a column.
            for owner, part in m["reason"]["parts"]:
                for site in part["causes"]:
                    if "Line" not in site["fact"]:
                        continue
                    slot, at = site["fact"]["Line"]
                    for row in range(a + 1, z + 1):
                        index[
                            raw[owner]["name"], row, slot, site["at"], site.get("way")
                        ].append((mid, record, tip, sorted(rows)))
    return index, {int(a): b for a, b in (d.get("rows") or {}).items()}


def compare(wanted, said):
    if not wanted:
        return "unidentified cause"
    if wanted == said:
        return "same rows"
    if wanted < said:
        return "extra page row"
    if said < wanted:
        return "missing page row"
    if wanted.isdisjoint(said):
        return "different rows"
    return "partial overlap"


def check(f):
    counts = Counter()
    details = []
    labels = Counter()
    lookup = anchors / "states" / (f + ".json")
    lane, others = states.candidates(run / "tables" / (f + ".json"), lookup)
    rendered, printed = panels(f)

    def count(k):
        counts[k] += 1

    for key, verdict, width, reply, errors in trials[f]:
        _, i, name, op = key
        count("repeats " + verdict)
        bound = lane[i, name]
        answer = None
        match = "no declaration and gap"
        if not bound:
            match = " + ".join(sorted(others[i, name])) or "no named line"
        elif len(bound) != 1:
            match = "several matching gaps"
        else:
            fn, ident, a, z, slot, point, edge, flags, claim = bound[0]
            hits = rendered[fn, i, slot, point, edge]
            if len(hits) != 1:
                match = "page has " + str(len(hits)) + " matching lines"
            else:
                answer = hits[0]
                mid, wire, text, decl = answer
                if printed and "MovedOut" in claim:
                    claim = {
                        "MovedOut": dict(
                            claim["MovedOut"],
                            lines=[printed[n] for n in claim["MovedOut"]["lines"]],
                        )
                    }
                elif printed and "Borrowed" in claim and claim["Borrowed"].get("line"):
                    loan = claim["Borrowed"]
                    claim = {"Borrowed": dict(loan, line=printed[loan["line"]])}
                match = "bound" if wire == claim else "page and table differ"
        if verdict != "same":
            match = "diagnostic did not reproduce"
        for code, msg, spans, children in errors:
            primary = [s for s in spans if s[4]]
            here = any(r == i and c <= width for r, c, *_ in primary)
            if code not in ("E0382", "E0381"):
                if (
                    op == "read"
                    and any(s[0] < i for s in primary)
                    and any(
                        r == i and c <= width and label
                        for r, c, _, _, _, label in spans
                    )
                ):
                    count("earlier conflict on read")
                    count(
                        "earlier read / " + code if code else "earlier read / no code"
                    )
                    if match == "bound":
                        count(
                            "earlier read / flagged "
                            + ("readable" if flags[0] else "unreadable")
                        )
                    details.append(
                        [
                            key,
                            code,
                            "earlier conflict on read",
                            spans,
                            match,
                            bound,
                            answer,
                        ]
                    )
                continue
            count(code)
            for r, c, _, _, primary_span, label in spans:
                if label:
                    category = "primary" if primary_span else "secondary"
                    labels[code, category, re.sub(r"`[^`]*`", "`…`", label)] += 1
            if not here:
                count(code + " elsewhere")
                why = [
                    (r, c)
                    for r, c, _, _, _, lab in spans
                    if lab and cause.search(lab) and "due to use in" not in lab
                ]
                inserted = [(r, c) for r, c in why if r == i and c <= width]
                if inserted and len(inserted) == len(why):
                    result = "caused by insertion"
                elif inserted:
                    result = "several causes including insertion"
                else:
                    result = "no insertion label"
                count(code + " elsewhere / " + result)
                details.append([key, code, "elsewhere", spans, match, result])
                continue
            count(code + " here")
            wanted = set()
            self_move = False
            for r, c, _, _, primary_span, label in spans:
                if not label:
                    continue
                if code == "E0381":
                    if "declared here" in label:
                        wanted.add(r)
                elif cause.search(label):
                    if (
                        "due to use in closure" in label
                        or "due to use in coroutine" in label
                    ):
                        count(code + " label / capture use")
                        continue
                    if r == i and c <= width and previous in label:
                        self_move = True
                    else:
                        wanted.add(r)
                    for k in (
                        "partially",
                        "method",
                        "closure",
                        "previous iteration",
                        "implicit",
                        "operator",
                        "await",
                    ):
                        if k in label:
                            count(code + " label / " + k)
            if self_move:
                count(code + " self on previous iteration")
            if len(wanted) > 1:
                count(code + " multiple rows")
            if match == "bound":
                count(code + " bound")
                said = set()
                if code == "E0382" and self_move and not wanted:
                    grade = "only inserted move"
                elif not wanted:
                    grade = "unidentified cause"
                elif code == "E0382":
                    if "MovedOut" not in wire:
                        grade = "another claim"
                    else:
                        if printed:
                            mapped = {printed.get(n) for n in wanted}
                            if mapped != wanted:
                                count("E0382 requires panel numbering")
                            wanted = mapped
                        typed = set(wire["MovedOut"]["lines"])
                        said = {
                            int(s)
                            for a in claim_numbers.findall(text)
                            for s in re.findall(r"L(\d+)", a)
                        }
                        grade = (
                            compare(wanted, said)
                            if said == typed
                            else "claim and words differ"
                        )
                        if grade == "same rows":
                            assert compare(wanted, said | {0}) != "same rows"
                            assert compare(wanted, said - {min(said)}) != "same rows"
                            count(code + " rejected extra and missing row")
                elif "NoValue" not in wire:
                    grade = "another claim"
                else:
                    said = set(decl)
                    grade = (
                        compare(wanted, said)
                        if "no value yet" in text
                        else "missing words"
                    )
                    if grade == "same rows":
                        assert compare(wanted, {0}) != "same rows"
                        count(code + " rejected different declaration")
                count(code + " bound / " + grade)
                for extra in (
                    "method call",
                    "into closure here",
                    "previous iteration",
                    "implicit call",
                    "partially moved",
                ):
                    if any(extra in (s[5] or "") for s in spans):
                        count(code + " / " + extra + " / " + grade)
                if len(wanted) > 1:
                    count(code + " / multiple / " + grade)
                if grade == "same rows":
                    count(code + " same / " + op)
                    continue
            else:
                grade = match
                count(code + " unmatched / " + match)
            details.append([key, code, grade, spans, match, bound, answer])
    return counts, labels, details


if __name__ == "__main__":
    trials = defaultdict(list)
    seen = set()
    with gzip.open(journal) if journal.suffix == ".gz" else journal.open() as src:
        for row in map(json.loads, src):
            key = tuple(row[0])
            if key in seen:
                raise ValueError(("duplicate question", key))
            seen.add(key)
            trials[key[0]].append(row)
    keys = sorted(trials)
    stats = Counter()
    pages = Counter()
    labels = Counter()
    details = {}
    with ProcessPoolExecutor(
        int(os.environ["STEVEDORE_THREADS"]), mp_context=get_context("fork")
    ) as pool:
        for f, (c, k, s) in zip(keys, pool.map(check, keys, chunksize=5), strict=True):
            stats.update(c)
            pages.update(c.keys())
            labels.update(k)
            if s:
                details[f] = s
    summary = {k: [n, pages[k]] for k, n in sorted(stats.items())}
    (run / "cause-lines.json.gz").write_bytes(
        gzip.compress(
            json.dumps(details, ensure_ascii=False, separators=(",", ":")).encode(),
            mtime=0,
        )
    )
    (run / "cause-lines.json").write_text(
        json.dumps(
            dict(counts=summary, labels=[[*k, n] for k, n in labels.most_common()]),
            ensure_ascii=False,
            indent=1,
        )
        + "\n"
    )
    print(
        run.name,
        "compiler labels",
        {k: v for k, v in summary.items() if " / " not in k or " bound / " in k},
    )
