"""Pair former hit paths on all changed drawings with the new claims.

Run with BEFORE AFTER REPORT SAMPLE TARGETS. REPORT is the verified
output of mixed_losses.py. SAMPLE and TARGETS go to hover_pieces.mjs.
"""
from collections import Counter
from pathlib import Path
from xml.etree.ElementTree import fromstring
import json
import sys

sys.path.insert(0, str(Path(__file__).parent))
from joined_hovers import ink, load


def lines(doc):
    return {e.get("data-rv-id"): e for e in fromstring(doc["timeline_panel"]).iter()
            if e.get("data-rv-kind") in ("line", "branch_line")}


def touch(el):
    return [c.get("points") for c in el if "transparent" in c.get("style", "")]


def chain(el):
    [path] = touch(el)
    return path.split()


def places(el):
    m = el["checks"]["marks"]
    return {s: m["list"][i] for s, i in m["elements"]}


def text(m, group):
    def join(parts, word):
        return parts[0] if len(parts) == 1 else ", ".join(parts[:-1]) + " " + word + " " + parts[-1]
    parts = [v["text"] for v in group["what"]]
    if parts[0].startswith(("the ", "what ", "a temporary ", "an element ", "a part ", "a slice ", "one of ")):
        parts[0] = parts[0][0].upper() + parts[0][1:]
    assert not m["may"]
    rows = join(["L" + str(r) for r in group["lines"]], "or")
    return f"{join(parts, 'and')} moved on {rows}, so you can’t use {m['whole']['text']} as a whole."


def main(a, b, report, sample, outfile):
    info = load(report)
    assert not info["errors"]
    expected = {}
    for item in info["details"]:
        ids, _, _, moved = item["new"]
        sentences = [text(moved, g) for g in [moved, *moved.get("also", [])]]
        by_id = expected.setdefault(item["program"], {})
        for i in ids:
            assert by_id.setdefault(i, sentences) == sentences
    sample.mkdir(parents=True, exist_ok=True)
    counts = Counter()
    targets = {}
    for name, captions in sorted(expected.items()):
        file = name + ".json.gz"
        page = (b / "pages" / file).resolve(strict=True)
        if not (sample / file).exists():
            (sample / file).symlink_to(page)
        assert (sample / file).resolve() == page
        old, new = load(a / "pages" / file), load(page)
        before, after = lines(old), lines(new)
        assert Counter(k for e in before.values() for k in ink(e)) == Counter(
            k for e in after.values() for k in ink(e)), name
        m, n = map(places, (old, new))
        gone = set(before) - set(after)
        counts["pages"] += 1
        counts["strokes before"] += len(before)
        counts["strokes after"] += len(after)
        counts["visible segments"] += sum(1 for e in after.values() for _ in ink(e))
        targets[name] = {}
        for mid in sorted(set(before) & set(after)):
            assert touch(before[mid]) == touch(after[mid])
            if new["claims"].get(mid) != old["claims"].get(mid):
                counts["changed on same target"] += 1
                targets[name][mid] = [[mid, chain(before[mid])]]
        for mid in sorted(set(after) - set(before)):
            item = n[mid]
            start, end = item["rows"]
            pieces = sorted([u for u in gone if m[u]["kind"] == item["kind"] and m[u]["on"] == item["on"]
                             and start <= m[u]["rows"][0] and m[u]["rows"][1] <= end],
                            key=lambda u: m[u]["rows"])
            path = []
            for u in pieces:
                a1, a2 = m[u]["rows"]
                assert a1 == start and a2 <= end and old["claims"][u]
                start = a2
                part = chain(before[u])
                assert not path or path[-1] == part[0]
                path.extend(part[1:] if path else part)
                gone.remove(u)
            assert start == end and chain(after[mid]) == path
            counts["pieces before"] += len(pieces)
            counts["joined after"] += 1
            targets[name][mid] = [[u, chain(before[u])] for u in pieces]
        assert not gone
        assert set(captions) == set(targets[name]), (name, set(captions) ^ set(targets[name]))
        for mid, words in captions.items():
            actual = json.loads(after[mid].get("data-rv-details"))["items"]
            assert [c["text"] for c in actual] == words, (mid, words, actual)
            if len(words) > 1:
                counts["multi-claim targets"] += 1
                for path in targets[name][mid]:
                    path.append(words)
    print(counts)
    outfile.write_text(json.dumps(dict(counts=counts, targets=targets), indent=2) + "\n")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
