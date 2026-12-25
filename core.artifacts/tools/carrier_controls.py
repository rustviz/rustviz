"""Test preserved positives and omissions at specific, independent joins."""
from collections import Counter
import gzip
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from carrier_paths import Replay
from carrier_inputs import Inputs
from mark_pairs import index


def tests():
    # Output row is the interval's end. The expected lender sets refer
    # to incoming definitions, *not* whether a function returns Some.
    yield "calls", "direct", "r", 6, "DATA"
    yield "calls", "joined", "r", 10, "fallback DATA"
    yield "calls", "one_way", "r", 14, ""
    yield "where", "alternatives", "choice", 13, ""
    yield "where", "single", "choice", 19, "a"
    yield "where", "optional", "choice", 24, ""
    yield "where", "joined", "choice", 29, "a b"
    yield "alternatives", "local", "choice", 7, ""
    yield "alternatives", "same", "choice", 11, "a"
    yield "alternatives", "optional", "choice", 15, ""
    yield "alternatives", "global", "choice", 19, ""
    yield "alternatives", "through_call", "result", 24, ""
    yield "alternatives", "moved", "copied", 29, ""
    yield "alternatives", "both", "pair", 33, "a b"
    yield "alternatives", "distinct_fields", "pair", 38, ""
    yield "alternatives", "over_write", "choice", 43, ""
    yield "alternatives", "successive", "choice", 47, ""
    yield "alternatives", "successive", "choice", 49, "b"
    yield "alternatives", "again", "choice", 56, "b"
    yield "alternatives", "again", "choice", 57, ""
    yield "flows", "swap", "pair", 5, "a b"
    yield "flows", "swap", "moved", 7, "a b"
    yield "flows", "call", "moved", 16, "a"
    yield "flows", "maybe", "moved", 22, ""
    yield "flows", "changing", "pair", 27, ""
    yield "flows", "projected", "copy", 34, "text|what earlier.label points to"
    yield "flows", "written", "value", 41, "text tag"


def check(row, state, claims, text, expected):
    what = state["what"]
    assert what["text"] == row and row in text
    assert len(claims) == 1
    if expected:
        shown = claims[0]["claim"]["IsBorrowing"]
        assert shown["what"] == what and "that borrows" in text
        names = [x["what"] for x in state["borrows"]]
        assert names == shown["borrows"] and [x["text"] for x in names] == expected
        assert all(name in text for name in expected)
    else:
        assert state == claims[0]["claim"]["Holds"]
        assert "borrows" not in text


def verify(root):
    results, errors, caught, pages = [], [], Counter(), {}
    for key, body, var, line, names in tests():
        try:
            if key not in pages:
                page = json.load(gzip.open(root / "pages" / (key + ".json.gz")))
                pages[key] = page["checks"], index(page)[0]
            data, records = pages[key]
            t, = [t for t in data["rustc"] if t["name"] == body]
            w, = [w for w in data["witnesses"] if w["body"] == t["body"]]
            mid, cause = next((k, cause) for k, (m, _, _) in records.items() if k.startswith(var + "@")
                              for b, group in m["reason"]["parts"] if b == t["body"] for cause in group["causes"]
                              if "Line" in cause["fact"] and cause["row"] == line)
            m, claims, hover = records[mid]
            text = hover[0][1]
            state = cause["data"]["State"]["Here"]["Carrier" if names else "Held"]
            expected = names.split("|") if "|" in names else names.split()
            check(var, state, claims, text, expected)
            proof = {}
            for loan in state.get("borrows", []):
                place = loan["what"]["place"]
                recipient = (state["what"]["place"]["local"],)
                gates = {}
                for graph in ("targets", "checked_targets"):
                    flow = (Inputs if key == "flows" else Replay)(t, place, graph)
                    ways = flow.incoming(w, cause["fact"]["Line"][1], recipient)
                    assert flow.origins and ways and all(v for v, route in ways), (loan, graph, flow.origins, ways)
                    gates[graph] = [flow.origins, ways]
                proof[loan["what"]["text"]] = gates
            for label in ("wrong holder", "extra lender"):
                try:
                    check("other" if label == "wrong holder" else var, state, claims, text,
                          expected if label == "wrong holder" else expected + ["other"])
                except (AssertionError, KeyError):
                    caught[label] += 1
                else:
                    raise AssertionError(label)
            results.append(dict(file=key, body=body, mark=mid, row=line, text=text, paths=proof))
        except Exception:
            import traceback
            errors.append([key, body, line, traceback.format_exc().splitlines()[-4:]])
    out = dict(verified=len(results), caught=caught, errors=errors, records=results)
    (root / "carrier-controls.json").write_text(json.dumps(out, ensure_ascii=False, indent=1) + "\n")
    print(len(results), "verified", len(errors), "errors", errors[:1])
    return bool(errors)


if __name__ == "__main__":
    sys.exit(verify(Path(sys.argv[1])))
