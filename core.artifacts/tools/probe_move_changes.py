"""Try one read per changed 'moved' claim and per part it names.

No judge rule is changed by this check. Read the original before the edit.
Require a primary E0382 at the extra use and a moved-here span at a claimed
instruction. Anonymous tuples use the same named control as in the judge.
Report inapplicable and unconfirmed edits separately.
"""

import gzip, json, sys, os, re
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "judge"))
from evidence import Body, prefix
import patterns

page = Path(sys.argv[1])
files = json.load(open(page / "sources.json"))
cases = json.load(gzip.open(page / "claim-changes.json.gz"))


def marked(k):
    doc = json.load(gzip.open(page / "pages" / (k + ".json.gz")))
    ins = doc["checks"]
    table = ins["marks"]
    marks = {h.replace(chr(57344), ""): table["list"][i] for h, i in table["elements"]}
    source = Path(files[k]).read_bytes()
    bodies = {x["body"]: Body(x, source) for x in ins["rustc"]}
    result = []
    for change, old, new, c in cases[k]:
        if not new or "MovedOut" not in c:
            continue
        mid = new[0]
        mark = marks[mid]
        m = c["MovedOut"]
        b = bodies[mark["body"]]
        row = mark["rows"][0]
        for w in m["what"]:
            assembly = dict(file=k, mid=mid, field=w, rows=m["lines"], may=m["may"], body=b.id)
            p = w["place"]
            v = b.variable(p)
            possible = []
            for e in b.events:
                # A move of the whole object also moves each field.
                if (
                    e["k"] != "Move"
                    or not prefix(e["place"], p)
                    or b.line(e["at"]) not in m["lines"]
                ):
                    continue
                a = e["at"]
                if not b.next_block[a[0]]["checked"]:
                    continue
                possible.append(
                    dict(
                        at=a,
                        place=e["place"],
                        span=b.site(a)["callsite"],
                        line=b.line(a),
                        imaginary=not b.active(a),
                        fields=e.get("fields"),
                        move_out=e["move_out"],
                    )
                )
            assembly["moves"] = possible
            diag = None
            element = any(
                isinstance(part, dict) and ("constant_index" in part or "subslice" in part)
                for part in p["projection"]
            )
            if element and m["whole"]:
                # "a slice of a" is not a Rust identifier. Check the
                # whole with an extra read and each operand in MIR.
                assembly["array"] = m["whole"]
                diag = patterns.read(source, row, m["whole"]["text"])
            elif w.get("var"):
                diag = patterns.read(source, row, w["text"])
            else:
                for e in possible:
                    if e.get("fields") and all(isinstance(f, str) for f in e["fields"]):
                        diag = patterns.named_tuple(b, v, e["fields"], row, e["span"], w["text"])
                        if diag:
                            break
            assembly["read"] = diag
            if not diag:
                answer = "unconfirmed"
            elif not possible:
                answer = "check projection"
            elif element and all(e["place"] == p for e in possible):
                answer = "array and MIR"
            elif w.get("var") and not any(e["span"] in diag["moves"] for e in possible):
                answer = "check line"
            else:
                answer = "moved"
            assembly["status"] = answer
            result.append(assembly)
    return result


def run():
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = [v for rows in pool.map(marked, sorted(cases)) for v in rows]
    by = Counter()
    marks = {}
    for v in results:
        k = v["file"], v["mid"]
        by[v["status"]] += 1
        if k not in marks or v["status"] != "moved":
            marks[k] = v["status"]
    rec = dict(by_operand=by, by_claim=Counter(marks.values()), records=results)
    print(page.name, "per operand", dict(rec["by_operand"]), "per claim", dict(rec["by_claim"]))
    (page / "move-probes.json.gz").write_bytes(
        gzip.compress(json.dumps(rec, indent=2, ensure_ascii=False).encode(), mtime=0)
    )


if __name__ == "__main__":
    run()
