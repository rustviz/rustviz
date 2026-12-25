"""Compare replacing drops with surviving contents, starting at rustc's two dumps."""
from collections import Counter
from pathlib import Path
import gzip
import html
import json
import sys
from xml.etree import ElementTree

sys.path.insert(0, str(Path(__file__).resolve().parent))
from box_exits import replay, triangles
from drop_census import actual, within, caption


def traces(t, place, stop, fork, expected):
    tracked = max((p for _, p in t["move_data"]["paths"] if within(p, place)),
                  key=lambda p: len(p["projection"]))
    result = replay(t, tracked, stop, None, fork, "checked_targets")
    assert result and all(state == "full" or isinstance(state, tuple) for state, _ in result), result
    assert {state == "full" for state, _ in result} == expected, (tracked, expected, result)
    if fork:
        left, right = fork["along"]
        assert left != right and ("full", left) in result
        assert any(state != "full" and via == right for state, via in result), (fork, result)
    elif expected == {False}:
        assert place == tracked
        assert all(any(pt == list(state) and t["move_data"]["paths"][idx][1] == place and not dummy
                       for pt, idx, dummy in t["move_data"]["moves"]) for state, _ in result)
    return [tracked, [[at, via, path] for (at, via), path in result.items()]]


def inspect(q, calls, stats):
    data = q["checks"]
    items = data["marks"]
    dots = {mid: items["list"][i] for mid, i in items["elements"] if items["list"][i]["kind"] == "Dot"}
    inks = {e.get("data-rv-id"): e for e in ElementTree.fromstring(q["timeline_panel"]).iter()
            if e.get("data-rv-kind") == "dot"}
    shapes = triangles(q)
    records = []
    for call in calls:
        b, at, owner = call["body"], call["origin"], call["owner"]
        t, = [z for z in data["rustc"] if z["body"] == b]
        w, = [z for z in data["witnesses"] if z["body"] == b]
        site, = [e for e in t["events"] if e["k"] == "DropSite" and e["at"] == at and e["replace"]]
        assert site["normal"] and within(site["place"], owner)
        group = [x for x in calls if x["body"] == b and x["origin"] == at]
        if any(x["owner"] != owner and within(x["owner"], owner) for x in group):
            stats["contained allocation"] += 1
            continue
        c, = [e for e in w["cleanup"] if e["replaced"] and e["place"] == owner and call["block"] in e["blocks"]]
        assert c["destructor"] and c["frequency"] == "Always" and w["locations"][c["at"]] == at
        assert c["jump"] is None
        hits = [(mid, r) for mid, m in dots.items() for body, g in m["reason"]["parts"]
                if b == body for r in g["causes"]]
        stores = {mid for mid, r in hits if w["locations"][r["at"]] == site["normal"]
                  and "Store" in r["data"].get("Event", {}).get("what", {})
                  and site["place"] in dots[mid]["on"]["Column"]["places"]}
        assert len(stores) == 1, (stores, call["function"], at, site["normal"])
        mid, = stores
        claims = q["claims"][mid]
        text = html.unescape(inks[mid].get("data-tooltip-text"))
        bullets = json.loads(inks[mid].get("data-rv-details"))["items"]
        assert any("OldDropped" not in item["claim"] for item in claims)
        drops = [(name, r, old) for name, r in hits if w["locations"][r["at"]] == at
                 if (old := r["data"].get("Event", {}).get("what", {}).get("Destruction", {}).get("Old"))
                 if within(owner, old["of"]["place"])]
        proof = []
        status = call["status"]
        if status == "field changes" and "contents" in c:
            # A second deallocation can intervene before the
            # innermost payload's own absent move path.
            inner = c["contents"]["place"]
            assert inner in site["absent"] and len(group) > 1
            assert all(step == "deref" for step in inner["projection"][len(owner["projection"]):])
            status = "payload conditional" if inner in site["initialized"] else "payload absent"
        stats[status] += 1
        if status in ("payload absent", "payload conditional"):
            payload = c["contents"]
            field = payload["place"]
            assert field in site["absent"] and within(owner, field) and field != owner
            assert set(field["projection"][len(owner["projection"]):]) == {"deref"}
            assert payload["inputs"][0][0] == c["inputs"][0][0] == {"Before": c["at"]}
            full = field in site["initialized"]
            assert payload["frequency"] == ("Sometimes" if full else "Never")
            assert len(drops) == int(full), (full, drops)
            if full:
                assert any(within(field, p) for _, p in call["payload_drops"])
                assert drops[0][2]["of"]["place"] == owner
            else:
                assert not call["payload_drops"]
                proof.append(traces(t, field, at, None, {False}))
        else:
            assert status == "field changes" and c["in_parts"]
            real = [p for bb, p in call["payload_drops"]]
            assert len(real) == len(drops) and all(any(old["of"]["place"] == p for _, _, old in drops)
                                                  for p in real), (real, drops)
            assert any(place in site["absent"] and place != owner for place in call["missing"])
        for name, r, old in drops:
            key = old["of"]["place"]
            conditional = old["frequency"] == "Conditional"
            x = w["cleanup"][r["fact"]["Cleanup"]]
            assert x["replaced"] and x["place"] == key and x["at"] == c["at"]
            if status == "payload conditional":
                assert conditional and x == c
                key = field
            raw = [e for e in t["runtime"] if not e["cleanup"] and e["at"] == at and e["glue"]
                   and actual(t, e) == key]
            assert raw and any(e["runtime"][0] in [bb for bb, p in call["payload_drops"] if p == key]
                               for e in raw), (key, raw)
            if conditional:
                fork, = r["forks"]
            else:
                fork = None
            proof.append(traces(t, key, at, fork, {False, True} if conditional else {True}))
            svg = inks[name]
            local = q["claims"][name]
            flat = html.unescape(svg.get("data-tooltip-text"))
            lines = json.loads(svg.get("data-rv-details"))["items"]
            assert caption({"Old": old}, local, flat, bullets=lines), (old, local, flat)
            for wrong in (dict(old, of=dict(old["of"], place={})), dict(old, noun="?"),
                          dict(old, frequency="Always" if conditional else "Conditional")):
                assert not caption({"Old": wrong}, local, flat, bullets=lines)
            stats["rejected substitutions"] += 3
        marked = [old for name, _, old in drops if name == mid]
        if owner == site["place"]:
            shown = [z["claim"]["OldDropped"] for z in claims if "OldDropped" in z["claim"]]
            assert len(shown) == len(marked)
            shape = ("Always" if any(e["frequency"] == "Always" for e in marked) else
                     "Sometimes" if marked else "Never")
            # Combined return dots also have a scope end. Require a
            # separate cleanup and the movement proof for its payload.
            ends = [(r, r["data"]["Event"]["what"]["Leaves"])
                    for name, r in hits if name == mid and "Cleanup" in r["fact"]
                    and "Leaves" in r["data"].get("Event", {}).get("what", {})]
            if ends and shape == "Never":
                for r, value in ends:
                    exit_site = w["cleanup"][r["fact"]["Cleanup"]]
                    assert w["locations"][r["at"]] != at and not exit_site["replaced"]
                    assert exit_site["contents"]["frequency"] == "Never" and not r.get("forks")
                    assert "Moved" in value["then"] and value["part"]["place"] == exit_site["contents"]["place"]
                    assert any(z["claim"].get("PartMoved") == dict(what=value["part"], **value["then"]["Moved"])
                               for z in claims)
                assert all("dropped" not in line["text"] for line in bullets)
                assert "dropped" not in text and shapes[mid] == dots[mid]["falls"] == "Never"
                stats["separate empty scope"] += 1
            else:
                assert shapes[mid] == dots[mid]["falls"] == shape, (mid, shape, shapes[mid], text)
                if not marked:
                    assert "dropped" not in text and all("dropped" not in line["text"] for line in bullets)
                else:
                    assert "dropped" in bullets[0]["text"]
            stats["replacement " + shape] += 1
        records.append(dict(body=b, source=at, receiver=owner, block=call["block"], status=status,
                            assignment=site["normal"], mark=mid, hover=text, drops=drops, paths=proof))
    return records


def main(root):
    all_calls = json.load(gzip.open(root / "box-calls.json.gz"))
    totals, records, errors = Counter(), {}, []
    for key, calls in all_calls.items():
        calls = [e for e in calls if e["replacement"]]
        if not calls:
            continue
        q = json.load(gzip.open(root / "pages" / (key + ".json.gz")))
        stats = Counter()
        try:
            records[key] = inspect(q, calls, stats)
        except Exception:
            import traceback
            errors.append([key, traceback.format_exc().splitlines()[-4:]])
        else:
            totals.update(stats)
    (root / "reset-proof.json").write_text(json.dumps(dict(programs=len(records), counts=totals, errors=errors,
                                                        records=records), indent=1, ensure_ascii=False) + "\n")
    print(root.name, totals, len(errors), "errors")
    for key, err in errors[:5]:
        print(key, str(err[1])[:180], str(err[-1])[:200])
    return bool(errors)


if __name__ == "__main__":
    sys.exit(max(main(Path(p)) for p in sys.argv[1:]))
