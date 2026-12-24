"""Run the fourth reader exactly as supplied. Record a second verdict on every probe.

Usage: python3 -IB reader_errors.py SCRATCH OUT READER_ARGS...
The first location is a new directory. The other arguments (including the
statistics and findings paths) after OUT go to the reader without change.
Read its findings too. A rejected insertion is distinct from an inaccessible
place. Moving a String that is used later is the simplest example.
"""

import gzip, hashlib, json, os, re, sys, tempfile
from collections import Counter, defaultdict
from pathlib import Path

home = Path(__file__).resolve().parents[1] / "reader-check" / "v4"
sys.path.insert(0, str(home))
import reader_check as reader

run = reader.run_rustc_json
original = reader.evaluate_rustc_group


def mentions(name, message, spans):
    # Rust diagnostics quote the place. Match the root of a projection,
    # including a dereference, but never a longer name or a field of x.
    root = r"(?:\(*\*\s*)*(?:r#)?" + re.escape(name) + r"(?=[.\[\s)`]|$)"
    return any(
        re.search("`" + root, text)
        for text in [message] + [label for _, _, label in spans]
    )


def capture(marker):
    # This is evidence to inspect, never permission to count a
    # disagreement as an agreement. A conflicting use can change the
    # capture (or make a closure FnOnce) in the modified function.
    return "the closure" in marker.lower() or "the async" in marker.lower()


def diagnostic(code, errors, line):
    if code == 0:
        return {"where": "accepted", "codes": []}
    if code < 0:
        return {"where": "interrupted", "codes": []}
    errors = [e for e in errors if e[0] in reader.BORROWCK_CODES]
    at = {
        c for c, m, s in errors if any(n == line and primary for n, primary, label in s)
    }
    if at:
        return {"where": "at use", "codes": sorted(at)}
    # A use added to a reference can extend it over an earlier
    # conflicting operation on the lender. The named variable of
    # the diagnostic may then differ from the one in the insertion.
    for kind, test in [
        ("across previous conflict", lambda n: n < line),
        ("later use", lambda n: n > line),
    ]:
        linked = {
            c
            for c, m, s in errors
            if any(n == line and not primary for n, primary, label in s)
            and any(n and test(n) and primary for n, primary, label in s)
        }
        if linked:
            return {"where": kind, "codes": sorted(linked)}
    return {"where": "other", "codes": sorted({c for c, m, s in errors})}


def observe(item):
    prog, src_path, probes = item
    calls = {}

    def record(source, edition, td, tag):
        result = run(source, edition, td, tag)
        if tag.startswith("p_"):
            index = int(tag[2:])
            assert index not in calls
            calls[index] = (edition, result[0], result[2])
        return result

    # Observe only. The group uses its original parser, compiler
    # results, follow-up probes, counters and skip conditions.
    reader.run_rustc_json = record
    try:
        answer = original(item)
    finally:
        reader.run_rustc_json = run

    src = Path(src_path).read_text()
    with tempfile.TemporaryDirectory() as td:
        baseline = {
            edition: run(src, edition, td, "base" + edition)[0]
            for edition, _, _ in calls.values()
        }
        cases = []
        for i, p in enumerate(probes):
            pk, bucket, ln, var, lbl, rv_id, tt, hdr, is_ref, op, allow = p
            case = dict(
                prog=prog,
                line=ln,
                var=lbl,
                mark=rv_id,
                operation=op,
                kind=pk,
                state=bucket,
                prediction=allow,
            )
            cases.append(case)
            if i not in calls:
                case.update(result="insertion baseline failed")
                continue
            edition, rc, errs = calls[i]
            if baseline[edition] != 0 or rc < 0:
                case.update(
                    result="compilation interrupted" if rc < 0 else "original failed"
                )
                continue
            at_line = [
                e for e in errs if any(l == ln and primary for l, primary, _ in e[2])
            ]
            named = [e for e in errs if mentions(lbl, e[1], e[2])]
            # The unmodified program compiled. A new diagnostic that
            # names the place counts even with no span on the probe.
            local = [e for e in at_line if e[0] in reader.BORROWCK_CODES]
            if local or named:
                case["result"] = "refused here" if local else "refused by name"
            elif rc == 0:
                case["result"] = "accepted"
            else:
                case["result"] = "unrelated or unnamed error"
            if (
                case["result"] == "refused by name"
                or (rc == 0) != allow
                or rc
                and not local
            ):
                case.update(
                    errors=errs,
                    header=hdr,
                    segment=tt,
                    capture_text=capture(hdr + " " + tt),
                )
            # Test presence again on a branch with no continuation.
            # Keep both answers even where the operation observer
            # needs only one. In particular an isolated use cannot
            # rule out a loan that a later use keeps alive.
            lines = src.splitlines()
            statement = {
                "read": f"let _ = core::hint::black_box(&{lbl});",
                "change": f"let _ = core::hint::black_box(&mut {lbl});",
                "move": f"core::mem::drop({lbl});",
            }[op]
            lines.insert(ln - 1, "if false { " + statement + " loop {} }")
            code, _, other = run("\n".join(lines), edition, td, f"isolated{i}")
            case.update(isolated=code, isolated_errors=other)
            case.update(
                straight=diagnostic(rc, errs, ln), branch=diagnostic(code, other, ln)
            )
            case["direction"] = "straight" if bucket.startswith("lent_") else "branch"
            chosen = case[case["direction"]]
            if chosen["where"] == "accepted":
                possible = True
            elif chosen["where"] in ("at use", "across previous conflict"):
                possible = False
            else:
                possible = None
            case["decision"] = (
                "unresolved"
                if possible is None
                else "same" if possible == allow else "different"
            )
            if case["decision"] != "same" or case["straight"] != case["branch"]:
                case.update(
                    errors=errs,
                    header=hdr,
                    segment=tt,
                    capture_text=capture(hdr + " " + tt),
                )
    out = Path(os.environ["RV_PROBE_DIR"]) / (
        hashlib.sha256(str((prog, src_path)).encode()).hexdigest() + ".json"
    )
    with out.open("x") as f:
        json.dump(cases, f)
    return answer


def totals(target):
    counts = Counter()
    by_op = defaultdict(Counter)
    examples = {}
    programs = defaultdict(set)
    rule = Counter()
    pairs = Counter()
    by_kind = defaultdict(Counter)
    unknown = []
    files = sorted(scratch.glob("*.json"))
    with gzip.open(target / "prediction-cases.jsonl.gz", "wt") as out:
        for file in files:
            for case in json.loads(file.read_bytes()):
                result = case["result"]
                labels = ["requested", result]
                if result in ("accepted", "refused here", "refused by name"):
                    labels.append("tested")
                    disagrees = case["prediction"] != (result == "accepted")
                    if disagrees:
                        labels.append("different")
                        if case.get("isolated") == 0:
                            kind = "accepted before diverging"
                        elif result == "accepted" and case.get("capture_text"):
                            kind = "accepted with capture in text"
                        else:
                            kind = "different " + result
                        labels.append(kind)
                    else:
                        labels.append("same")
                else:
                    labels.append("unresolved")
                for key in labels:
                    programs[key].add(case["prog"])
                    counts[key] += 1
                    by_op[key][case["operation"]] += 1
                    if key not in examples or len(str(case)) < len(str(examples[key])):
                        examples[key] = case
                decision = case.get("decision", "baseline unavailable")
                rule[decision] += 1
                chosen = case.get("direction", "-")
                by_kind[(case["state"] + " / " + case["operation"] + " / " + chosen)][
                    decision
                ] += 1
                if "direction" in case:
                    pairs[
                        " / ".join(
                            (
                                case["state"],
                                case["straight"]["where"],
                                case["branch"]["where"],
                            )
                        )
                    ] += 1
                if decision in ("different", "unresolved"):
                    unknown.append(case)
                print(
                    json.dumps(case, ensure_ascii=False, separators=(",", ":")),
                    file=out,
                )
    result = dict(
        reader=hashlib.sha256((home / "reader_check.py").read_bytes()).hexdigest(),
        groups=len(files),
        counts=counts,
        programs={k: len(v) for k, v in programs.items()},
        operations=by_op,
        examples=examples,
    )
    (target / "prediction.json").write_text(
        json.dumps(result, indent=2, sort_keys=True) + "\n"
    )
    (target / "directions.json").write_text(
        json.dumps(
            dict(decisions=rule, states=by_kind, combinations=pairs),
            indent=2,
            sort_keys=True,
        )
        + "\n"
    )
    with gzip.open(target / "directions-review.json.gz", "wt") as f:
        json.dump(unknown, f)
    print("Use and continuation", dict(rule), flush=True)
    stats = Path(sys.argv[sys.argv.index("--stats-out") + 1])
    raw = json.loads(stats.read_bytes())
    assert counts["requested"] == raw["pred_tested"] + raw["pred_skipped"], (
        counts,
        raw,
    )
    print("All diagnostics", len(files), "programs", dict(counts), flush=True)


if __name__ == "__main__":
    scratch, target = map(Path, sys.argv[1:3])
    del sys.argv[1:3]
    scratch.mkdir(parents=True)
    target.mkdir(parents=True, exist_ok=True)
    os.environ["RV_PROBE_DIR"] = str(scratch)
    reader.evaluate_rustc_group = observe
    reader.main()
    totals(target)
