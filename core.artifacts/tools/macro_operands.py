"""Generate and inspect expressions in macro arguments, guards and closures.

The expected answer is fixed before compilation by the wrapper. Layout
pairs must give identical answers. Match every claim back to the MIR
borrow and the token of its method, then check the hover separately.
"""

from pathlib import Path
from itertools import product
import collections, gzip, json, sys
from xml.etree.ElementTree import fromstring

WRAPPERS = {
    "macro_operand": [
        ("let _=expr;", False),
        ("assert!(expr);", False),
        ("assert_eq!(expr,true);", False),
        ("assert_eq!(true,expr);", False),
        ("debug_assert!(expr);", True),
        ("debug_assert_eq!(expr,true);", True),
        ('assert!(flag, "{}", expr);', True),
        ('assert_eq!(flag,true, "{}", expr);', True),
        ("let _=matches!(opt,Some(_) if expr);", True),
        ("assert!(matches!(opt, Some(_) if expr));", True),
        ("if flag { assert!(expr) }", False),
    ],
    "nested_operand": [
        ("assert_ne!(expr,false);", False),
        ("debug_assert_ne!(expr,false);", True),
        ("debug_assert!(expr && flag);", True),
        ("debug_assert!(flag && expr);", True),
        ("debug_assert!(flag || expr);", True),
        ("let _=matches!(opt, Some(1|3) if expr);", True),
        ("debug_assert!(matches!(opt, Some(_) if expr));", True),
        ("assert!({ debug_assert!(expr); true });", True),
        ("assert_eq!({ debug_assert!(expr); true },flag);", True),
        ("debug_assert!({ assert!(expr); true });", True),
        ('assert!(flag, "{:?}", { assert!(expr); true });', True),
        ("assert!(flag || { assert!(expr); true });", False),
        ("assert!(if flag { expr } else { true });", False),
        ("assert!(match opt { Some(_) => expr, _ => false });", False),
        ("assert!(match opt { Some(_) if expr => true, _ => false });", False),
        ("assert!(flag && expr);", False),
        ("assert!(flag || expr);", False),
        ("assert_eq!(matches!(opt,Some(_)),expr);", False),
        ("let _=if !flag {expr} else {false};", False),
        ("let _=flag && { assert!(expr);true };", False),
        ("let fn1=|| {assert!(expr)};let _=fn1;", False),
        ("let fn1=|| {debug_assert!(expr)};let _=fn1;", True),
    ],
}


def cases(group):
    for (wrapper, skip), context, test, expanded in product(
        WRAPPERS[group],
        [
            "test",
            "{debug_assert!(flag); test}",
            "{assert!(flag); test}",
            "{let _=matches!(opt, Some(_));test}",
            "{let _=flag && flag;test}",
            "matches!(opt, Some(_)) || test",
            "flag && test",
        ],
        [
            "x.is_empty()",
            "!flag || x.is_empty()",
            "flag && x.is_empty()",
            "if flag { x.is_empty() } else { false }",
            "match opt { Some(_) => x.is_empty(), None => false }",
        ],
        [0, 1],
    ):
        body = wrapper.replace("expr", context.replace("test", test))
        if expanded:
            body = (
                body.replace(" || ", " ||\n  ")
                .replace(" && ", " &&\n  ")
                .replace("; ", ";\n  ")
                .replace("x.is_empty()", "\n   x\n      .is_empty()\n")
            )
        yield "fn check(x:String, flag:bool, opt:Option<usize>) {\n    " + body + "\n}\n", (
            wrapper,
            context,
            test,
            expanded,
            skip,
        )


def generate(target):
    for group in WRAPPERS:
        folder = target / group
        folder.mkdir(exist_ok=True, parents=True)
        tests = {}
        for i, (code, spec) in enumerate(cases(group)):
            name = f"{group}_{i:04}"
            tests[name] = spec
            (folder / (name + ".rs")).write_text(code)
        (folder / "inputs.json").write_text(json.dumps(tests, indent=1) + "\n")
        print(group, len(tests))


def check_borrow(body, positions, c):
    """Check the Ref, what is borrowed and the receiver used by the call."""
    lend = c["data"]["Event"]["what"]["Transfer"]["Lend"]
    value = lend["from"]["value"]
    place = value["what"]["place"]
    loan = value.get("loan")
    at = positions[c["at"]]
    call = positions[lend["to"]["at"]["Call"]]
    borrows = [
        e
        for e in body["events"]
        if e["at"] == at
        and e["k"] == "Borrow"
        and e["kind"] == "Shared"
        and e["place"] == place
        and e["loan"] == loan
    ]
    if len(borrows) != 1:
        return "missing or ambiguous MIR borrow"
    store = borrows[0]["store"]
    if not any(
        e["at"] == at
        and e["k"] == "Assignment"
        and e["op"] == "Ref"
        and e["place"] == store
        for e in body["events"]
    ):
        return "missing reference"
    if not any(
        e["at"] == call
        and e["k"] == "CallResult"
        and e["callee"] == "std::string::String::is_empty"
        for e in body["events"]
    ):
        return "wrong function"
    if not any(
        e["at"] == call
        and e["k"] in ("Move", "Copy")
        and e["op"] == "Call"
        and e["place"] == store
        for e in body["events"]
    ):
        return "wrong receiver"
    issued = [l for l in body["loans"] if l["loan"] == loan]
    if loan is not None:
        if (
            len(issued) != 1
            or issued[0]["at"] != at
            or issued[0]["kind"] != "Shared"
            or issued[0]["place"] != place
            or issued[0]["store"] != store
        ):
            return "wrong loan"
    else:
        # rustc_borrowck::PlaceExt::ignore_borrow excludes dereferences
        # of a shared reference from BorrowSet. Require the actual capture.
        env = body["vars"][place["local"]]
        if (
            body["kind"] != "Closure"
            or issued
            or any(l["at"] == at for l in body["loans"])
            or not env["arg"]
            or not env["immutable_ref"]
            or env["static"]
            or not lend["duration"]["Borrow"]["reborrow"]
            or place["projection"][:1] != ["deref"]
            or place["projection"][-1:] != ["deref"]
            or not any(
                cap["mode"] == "Shared" and cap["place"] == "x"
                for cap in env["captures"]
            )
            or not any(n["name"] == "x" and n["place"] == place for n in env["names"])
        ):
            return "unproved reborrow through capture"


def controls(body, positions, c):
    """Break individual links in a previously checked call, without changing the original."""
    lend = c["data"]["Event"]["what"]["Transfer"]["Lend"]
    value = lend["from"]["value"]
    at = positions[c["at"]]
    call = positions[lend["to"]["at"]["Call"]]
    events = body["events"]
    for title, where, kinds, expected in [
        ("borrow", at, {"Borrow"}, "missing or ambiguous MIR borrow"),
        ("reference", at, {"Assignment"}, "missing reference"),
        ("receiver", call, {"Move", "Copy"}, "wrong receiver"),
        ("callee", call, {"CallResult"}, "wrong function"),
    ]:
        kept = [e for e in events if e["at"] != where or e["k"] not in kinds]
        yield title, expected, check_borrow(dict(body, events=kept), positions, c)
    if value.get("loan") is not None:
        fewer = [e for e in body["loans"] if e["loan"] != value["loan"]]
        yield "loan", "wrong loan", check_borrow(dict(body, loans=fewer), positions, c)
    else:
        local = value["what"]["place"]["local"]
        for title, change in [
            ("capture", {"captures": []}),
            ("name", {"names": []}),
            ("shared reference", {"immutable_ref": False}),
        ]:
            vs = list(body["vars"])
            vs[local] = dict(vs[local], **change)
            yield title, "unproved reborrow through capture", check_borrow(
                dict(body, vars=vs), positions, c
            )


def verify(folder, root):
    tests = json.loads((folder / "inputs.json").read_text())
    total = collections.Counter()
    rejected = collections.Counter()
    problems = []
    diff = []
    results = {}
    for k, (wrap, ctx, test, expanded, skipped) in tests.items():
        path = root / "pages" / (k + ".json.gz")
        if not path.exists():
            problems.append((k, "missing"))
            continue
        data = json.load(gzip.open(path))
        source = (folder / (k + ".rs")).read_bytes()
        positions = {w["body"]: w["locations"] for w in data["checks"]["witnesses"]}
        rustc = {b["body"]: b for b in data["checks"]["rustc"]}
        m = data["checks"]["marks"]
        ids = dict(m["elements"])
        text = []
        cases = []
        for elem in fromstring(data["timeline_panel"]).iter():
            mid = elem.get("data-rv-id", "")
            if (
                not mid.startswith("x@")
                or elem.get("data-rv-kind") != "dot"
                or "borrow" not in mid
            ):
                continue
            entry = m["list"][ids[mid]]
            for body, fields in entry["reason"]["parts"]:
                for c in fields["causes"]:
                    if c.get("sign", {}).get("name") != "is_empty":
                        continue
                    event = c["data"]["Event"]
                    loan = event["what"]["Transfer"]["Lend"]["from"]["value"].get(
                        "loan"
                    )
                    issue = check_borrow(rustc[body], positions[body], c)
                    if issue:
                        problems.append((k, issue, body, loan))
                    else:
                        for title, expected, actual in controls(
                            rustc[body], positions[body], c
                        ):
                            if expected == actual:
                                rejected[title] += 1
                            else:
                                problems.append((k, "control", title, expected, actual))
                    total["no loan number" if loan is None else "numbered loan"] += 1
                    if event["when"] is not None:
                        problems.append((k, "unexpected heading", event["when"]))
                    start, end = c["sign"]["token"]
                    if source[start:end] != b"is_empty":
                        problems.append((k, "token", start, end))
                    for fork in c.get("forks", []):
                        block = rustc[body]["blocks"][fork["at"]]
                        paths = {target[0] for target in block["checked_targets"]}
                        if (
                            fork["entering"]
                            or len(set(fork["along"])) != 2
                            or not paths.issuperset(fork["along"])
                        ):
                            problems.append((k, "fork", fork, block))
                    cases.append(
                        (body, c["at"], loan, event["may"], c.get("forks", []))
                    )
                    if event["may"] != skipped or bool(c.get("forks")) != skipped:
                        problems.append((k, "evidence", mid, event["may"], skipped))
            for item in json.loads(elem.get("data-rv-details"))["items"]:
                if "is_empty" not in item["text"]:
                    continue
                text.append((mid, item["text"]))
                if (" may " in item["text"]) != skipped:
                    problems.append((k, "words", mid, item["text"], skipped))
        total["pages"] += 1
        total["calls"] += len(cases)
        total["labels"] += len(text)
        total["repeated calls"] += int(len(cases) > 1)
        total["distinct dots"] += len(set(q[0] for q in text))
        total["repeated labels"] += int(len(text) > 1)
        if not text or not cases:
            problems.append((k, "absent", len(cases), len(text)))
        if len({tuple(q[:3]) for q in cases}) != len(cases):
            problems.append((k, "same loan twice", cases))
        if len(cases) != 1 + int("1|3" in wrap):
            problems.append((k, "guard count", len(cases), wrap))
        results[k] = (text, cases)
    vals = list(results)
    for k, j in zip(vals[::2], vals[1::2]):
        if [v[3] for v in results[k][1]] != [v[3] for v in results[j][1]]:
            diff.append([k, j])
    print(root.name, len(problems), len(diff), total, rejected)
    print(collections.Counter(z[1] for z in problems))
    for f in problems[:5]:
        print(str(f)[:172])
    (root / "verified.json").write_text(
        json.dumps(
            dict(
                total=total,
                rejected=rejected,
                problems=problems,
                diff=diff,
                results=results,
            ),
            ensure_ascii=False,
            indent=1,
        )
        + "\n"
    )

    if problems or diff:
        raise SystemExit(1)


if __name__ == "__main__":
    if sys.argv[1] == "make":
        generate(Path(sys.argv[2]))
    else:
        verify(Path(sys.argv[1]), Path(sys.argv[2]))
