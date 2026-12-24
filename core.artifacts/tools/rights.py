"""Check the finished header against the independent compiler dump.

The second pass uses ask.py's unaltered archive. Join by HIR declaration,
body and insertion site, including statements with no line on the page.
Keep errors on the edit separate from errors elsewhere in the program.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, html, json, os, re, sys
from xml.etree import ElementTree

pages, inventory, markers, archive, dest = map(Path, sys.argv[1:6])
sources = json.load(open(pages / "sources.json"))
suffix = " isn’t mut, so you can’t reassign it or borrow it mutably."
workers = int(os.environ["STEVEDORE_THREADS"])


def verify(entry):
    key, item = entry
    out = Counter()
    bad = []
    samples = defaultdict(list)
    scope = {}
    links = {}
    if item:
        path = item["program"]
        op = inventory / "tables" / (path + ".json")
        index = json.loads(op.read_bytes())
        for table in index["bodies"]:
            links[table["name"]] = table["bindings"]
    page = json.load(gzip.open(pages / "pages" / (key + ".json.gz")))
    marks = page["checks"]["marks"]
    bodies = {b["body"]: b for b in page["checks"]["rustc"]}
    xml = ElementTree.fromstring(page["timeline_panel"])
    svg = {
        el.get("data-rv-id"): html.unescape(el.get("data-tooltip-text", ""))
        for el in xml.iter()
        if el.get("data-rv-kind") == "header"
    }
    # Multiple drawn pieces can refer to one header; count marks once.
    seen = set()
    for mid, pos in marks["elements"]:
        m = marks["list"][pos]
        if m["kind"] != "Header" or (mid, pos) in seen:
            continue
        seen.add((mid, pos))
        out["headers"] += 1
        label = m["on"]["Column"]["label"]
        b = bodies[m["body"]]
        fn = b["name"]
        group = m["on"]["Column"]["places"]
        claims = [c["claim"] for c in page["claims"].get(mid, [])]
        not_mut = [c["NotMut"]["what"] for c in claims if "NotMut" in c]
        says = len(not_mut) > 0
        rendered = svg.get(mid, "")
        if len(not_mut) > 1 or rendered.count(suffix) != len(not_mut):
            bad.append(["wire", mid, rendered, not_mut])
        if says and (
            label + suffix not in rendered or not_mut[0]["place"] not in group
        ):
            bad.append(["different subject", mid, label, not_mut, group, rendered])
        roots = []
        for q in group:
            i = q["local"]
            var = b["vars"][i]
            if var["static"] or var["guard_ref"]:
                continue
            if not q["projection"]:
                if (var["user"] or var["arg"]) and any(
                    not n["place"]["projection"] for n in var.get("names", [])
                ):
                    roots.append(
                        (q, var["mutable"], "reference" if var["ref"] else "value")
                    )
                continue
            if not var.get("captures"):
                continue
            names = [n for n in var.get("names", []) if n["place"] == q]
            if not names:
                continue
            field = next(
                x["field"]
                for x in q["projection"]
                if isinstance(x, dict) and "field" in x
            )
            up = var["captures"][field]
            receiver = (
                "FnMut"
                if var["ty"].startswith("&mut ")
                else "Fn" if var["ref"] else "by value"
            )
            out["capture " + up["mode"] + " / " + receiver] += 1
            if up["path"]:
                out["projected capture"] += 1
            else:
                roots.append(
                    (
                        q,
                        up["mutable"],
                        "captured reference" if up["reference"] else "captured value",
                    )
                )
        if len(roots) != 1:
            out["not a single declaration"] += 1
            if says:
                bad.append(["not a binding", mid, group, roots])
            continue
        q, mutable, kind = roots[0]
        out[("mutable " if mutable else "fixed ") + kind] += 1
        if says != (not mutable):
            bad.append(["header disagrees with compiler", mid, kind, mutable, rendered])
        else:
            out["header agrees"] += 1
            # Invert the answer. The same test must reject it.
            assert (not says) != (not mutable)
            out["rejected inverted answer"] += 1
        if not item:
            continue
        slot = {
            c["fact"]["Header"]
            for _, part in m["reason"]["parts"]
            for c in part["causes"]
            if "Header" in c["fact"]
        }
        identities = {
            tuple(links[fn][str(s)]) for s in slot if str(s) in links.get(fn, {})
        }
        if len(identities) != 1:
            out["header missing binding identity"] += 1
            continue
        address = (fn, next(iter(identities)))
        if address in scope:
            bad.append(["two columns for one binding", mid, scope[address]])
        scope[address] = (mid, says, kind)

    if not item:
        return key, out, bad, samples
    loc = markers / "states" / (path + ".json")
    if not loc.exists():
        out["no insertion copy"] += 1
        return key, out, bad, samples
    sites = defaultdict(list)
    for fn, row, name, ident in json.loads(loc.with_suffix(".lookup").read_bytes()):
        sites[row, name].append((fn, tuple(ident)))
    state = {}
    for row, fn, n, variables, ids, *_ in json.loads(loc.read_bytes()):
        for name, _, slot, _, flow, *_ in variables:
            if str(slot) in ids:
                state[fn, tuple(ids[str(slot)]), row, name] = flow
    reached = set()
    for line, record in item.get("lines", {}).items():
        row = int(line)
        for name, probes in record["vars"].items():
            out["binding and site"] += 1
            at = sites[row, name]
            if len(at) != 1:
                out["nonunique insertion identity"] += 1
                continue
            fn, ident = at[0]
            if (fn, ident) not in scope:
                out["insertion without matching header"] += 1
                continue
            mid, says, kind = scope[fn, ident]
            reached.add((fn, ident))
            flow = state.get((fn, ident, row, name), {})
            phase = "unsure"
            if record["unreachable"]:
                phase = "unreachable"
            elif flow:
                if flow["present"] and not flow["absent"]:
                    phase = "initialized"
                elif flow["ever"]:
                    phase = "possibly assigned before"
                else:
                    phase = "not yet initialized"
            for op in ("mut", "assign"):
                issues = probes[op]
                where = [e for e in issues if e[1] == "here"]
                codes = sorted(str(e[0]) for e in where)
                reason = (
                    "missing mut"
                    if set(codes) & {"E0384", "E0596"}
                    else "+".join(codes) or ("elsewhere" if issues else "accepted")
                )
                out[
                    op
                    + " "
                    + ("told" if says else "unsaid")
                    + " / "
                    + phase
                    + " / "
                    + reason
                ] += 1
                issue = None
                if says and phase == "initialized" and reason != "missing mut":
                    issue = (
                        op
                        + " / "
                        + (
                            "accepted despite header"
                            if reason == "accepted"
                            else "other diagnostic"
                        )
                    )
                if not says and reason == "missing mut":
                    issue = op + " / missing header"
                if issue:
                    samples[issue].append([mid, row, name, kind, reason, issues])
    out["headers reached in insertion copies"] += len(reached)
    out["headers without a resolved use probe"] += len(scope.keys() - reached)
    return key, out, bad, samples


def items():
    ids = {str(Path(v).resolve()): k for k, v in sources.items()}
    done = set()
    for entry in map(json.loads, gzip.open(archive)):
        k = ids.get(str(Path(entry["program"]).resolve()))
        if k:
            assert k not in done
            done.add(k)
            yield k, entry
    for k in sorted(set(sources) - done):
        yield k, None


if __name__ == "__main__":
    stats, programs = Counter(), Counter()
    violations, review = {}, defaultdict(dict)
    with ProcessPoolExecutor(workers) as pool:
        for key, out, bad, groups in pool.map(verify, items(), chunksize=8):
            stats.update(out)
            programs.update(out.keys())
            if bad:
                violations[key] = bad
            for tag, records in groups.items():
                review[tag][key] = records
    assert programs["headers"] <= len(sources)
    counts = {k: [v, programs[k]] for k, v in sorted(stats.items())}
    hdr = {
        "programs": len(sources),
        "headers": counts["headers"],
        "mismatches": [sum(map(len, violations.values())), len(violations)],
        "questions for review": {
            k: [sum(map(len, v.values())), len(v)] for k, v in review.items()
        },
    }
    print(pages.name, hdr, flush=True)
    (dest / "rights.json").write_text(
        json.dumps(dict(**hdr, counts=counts), indent=2) + "\n"
    )
    (dest / "rights.json.gz").write_bytes(
        gzip.compress(
            json.dumps(
                dict(headers=violations, diagnostics=review), ensure_ascii=False
            ).encode(),
            mtime=0,
        )
    )
