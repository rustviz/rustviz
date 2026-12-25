"""Match open Box ladders to the original move paths and real field drops.

Replay from the entry for each field. Even an unused sibling can have a
real drop instruction without its own borrow-checker move path. Its nearest
tracked prefix must survive. Check the original allocation call separately.
"""
from collections import Counter
from pathlib import Path
import gzip
import json
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from box_exits import replay, triangles
from drop_census import actual, within


def match(raw, table, call, allocation):
    point = allocation["at"]
    place = allocation["place"]
    assert allocation["frequency"] == "Always"
    assert table["locations"][point] == call["origin"] and call["block"] in allocation["blocks"]
    assert place == call["owner"] and allocation["destructor"] and not call["replacement"]
    assert allocation["in_parts"] and not allocation["member"]
    gates = []
    for sample, flags in allocation["inputs"]:
        assert flags["present"] and not flags["absent"] and flags["partial"], flags
        if "Along" in sample:
            gates.append([table["locations"][n] for n in table["edges"][sample["Along"]]])
        else:
            assert sample == {"Before": point}
            gates.append(None)
    paths = [p for parent, p in raw["move_data"]["paths"] if within(place, p)]
    parts = []
    for path in call["missing"]:
        if all(step == "deref" for step in path["projection"][len(place["projection"]):]):
            continue
        arrived = [replay(raw, path, call["origin"], gate, None) for gate in gates]
        moves = []
        for states in arrived:
            for (at, _), route in states.items():
                if isinstance(at, tuple):
                    moves.append([at, route])
        if moves:
            parts.append([path, moves])
    assert parts, ("no field move", call["missing"])
    drops = []
    for block, child in call["payload_drops"]:
        glue, = [e for e in raw["runtime"] if e["runtime"][0] == block and
                 e["at"] == call["origin"] and not e["cleanup"] and e["glue"]]
        assert actual(raw, glue) == child
        case, = [c for c in table["cleanup"] if c["at"] == point and c["jump"] == allocation["jump"]
                 and c["place"] == child and block in c["blocks"]]
        prefix = max((p for p in paths if within(p, child)), key=lambda p: len(p["projection"]))
        evidence = [replay(raw, prefix, call["origin"], gate, None) for gate in gates]
        states = {v for arrived in evidence for v, _ in arrived}
        assert states
        rate = "Never" if "full" not in states else ("Sometimes" if len(states) > 1 else "Always")
        assert rate == case["frequency"], (child, prefix, rate, case["frequency"], case["tested"] if "tested" in case else [])
        drops.append(dict(block=block, field=child, nearest=prefix, ty=glue["type"], frequency=rate,
                          paths=[[value, route] for arrived in evidence for (value, _), route in arrived.items()]))
    return dict(body=raw["body"], function=raw["name"], origin=call["origin"], block=call["block"],
                owner=place, jump=allocation["jump"], gates=gates, moves=parts, drops=drops)


def examine(key, root, calls):
    page = json.load(gzip.open(root / "pages" / (key + ".json.gz")))
    raw = {r["body"]: r for r in page["checks"]["rustc"]}
    tables = {t["body"]: t for t in page["checks"]["witnesses"]}
    cases = []
    for call in calls:
        t = tables[call["body"]]
        for c in t["cleanup"]:
            if (c["place"] != call["owner"] or c["replaced"] or not c["destructor"]
                    or not c["in_parts"] or c["member"] or call["block"] not in c["blocks"]
                    or c["frequency"] != "Always"):
                continue
            cases.append(match(raw[call["body"]], t, call, c))
    return cases


def main(root):
    data = json.load(gzip.open(root / "box-calls.json.gz"))
    checked = {}
    errors = []
    for key, calls in data.items():
        try:
            cases = examine(key, root, calls)
        except Exception as exc:
            import traceback
            errors.append([key, str(exc)[:400], traceback.format_exc().splitlines()[-4:]])
        else:
            if cases:
                checked[key] = cases
    found = [c for records in checked.values() for c in records]
    counts = Counter(d["frequency"] for c in found for d in c["drops"])
    info = dict(programs=len(checked), allocations=len(found),
                no_field_drops=sum(not c["drops"] for c in found), drops=counts, errors=errors)
    with gzip.GzipFile(root / "box-parts.json.gz", "wb", mtime=0) as dest:
        dest.write(json.dumps(checked, ensure_ascii=False, separators=(",", ":")).encode())
    (root / "box-parts.json").write_text(json.dumps(info, ensure_ascii=False, indent=1) + "\n")
    print(root.name, len(checked), len(found), counts, len(errors), "errors")
    for key, message, trace in errors[:4]:
        print(key, trace[0:2], message)
    return bool(errors)


if __name__ == "__main__":
    sys.exit(max(main(Path(d)) for d in sys.argv[1:]))
