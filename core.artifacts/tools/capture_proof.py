"""Compare rustc's own captures with and without each accepted insertion.

Keep the original compiler answers intact. A program with a different
environment is evidence about a different closure. Compare the exact field.
"""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import collections, gzip, importlib.util, json, os, re, sys, tempfile

ask_file, results, dest = map(Path, sys.argv[1:])
workers = int(os.environ["STEVEDORE_THREADS"])
spec = importlib.util.spec_from_file_location("ask", ask_file)
ask = importlib.util.module_from_spec(spec)
sys.argv = [str(ask_file), ".", str(results), str(workers)]
spec.loader.exec_module(ask)


def compiler(text):
    with tempfile.TemporaryDirectory() as work:
        good, msgs = ask.rustc(
            work, text, "-Zdump-mir=built", f"-Zdump-mir-dir={work}/mir"
        )
        errors = [
            (ask.code(m), m["message"])
            for m in msgs
            if m.get("level") == "error" and m.get("spans")
        ]
        if not good:
            return errors, []
        return errors, [p.read_text() for p in Path(work, "mir").glob("*.mir")]


def fixed_capture():
    # Changing a Copy operand to one that has to move changes the result
    # with the same required bound. The mutable use keeps a FnMut context.
    template = """fn twice(mut f: impl FnMut()) { f(); f(); }
fn demo() {
    let mut text = String::from("a");
    twice(|| {
        text.push('x');
        ACTION
    });
}
"""
    evidence = []
    for action, expected in (
        ("drop(text.len());", None),
        ("let _ = &mut text;", None),
        ("drop(text);", "E0507"),
    ):
        text = template.replace("ACTION", action)
        errs, mirs = compiler(text)
        assert [code for code, _ in errs] == ([expected] if expected else []) and bool(
            mirs
        ) == (not expected), (action, errs)
        evidence.append(
            dict(
                source=text,
                errors=errs,
                fields=[
                    l.strip()
                    for m in mirs
                    for l in m.splitlines()
                    if "debug text => " in l
                ],
            )
        )
    copy = (
        template.replace('String::from("a")', "0u32")
        .replace("text.push('x');", "text += 1;")
        .replace("ACTION", "drop(text);")
    )
    errs, mirs = compiler(copy)
    fields = [l.strip() for m in mirs for l in m.splitlines() if "debug text => " in l]
    assert not errs and any(": &mut u32" in p for p in fields)
    evidence.append(dict(source=copy, errors=errs, fields=fields))
    return evidence


def field(mirs, fn, expr):
    # MIR's parent path for a method can include the span of the impl.
    # Require a unique match, including method and nested closure ids.
    parent, *nested = fn.split("::{closure")
    if not nested:
        return []
    suffix = parent.rsplit("::", 1)[-1] + "".join("::{closure" + x for x in nested)
    debug = expr.replace(".", "__")
    result = []
    for mir in mirs:
        sig = re.search(r"^fn (.+?)\(_1: (.*)$", mir, re.M)
        if not sig or sig[1].split("::")[-(len(nested) + 1) :] != suffix.split("::"):
            continue
        for place in re.findall(
            r"^\s*debug " + re.escape(debug) + r" => (.*?);", mir, re.M
        ):
            result.append(dict(signature=sig[0], place=place, variable=debug))
    return result


def kind(place):
    if place.startswith("(*(") and ": &mut " in place:
        return "mutable"
    if place.startswith("(*(") and ": &" in place:
        return "shared"
    if re.fullmatch(r"\((?:\(\*_1\)|_1)\.\d+: .+\)", place):
        return "owned"


def compare(before, after, op):
    if len(before) != 1 or len(after) != 1 or not op in ("move", "assign", "mut"):
        return "review capture"
    a, b = before[0]["place"], after[0]["place"]
    expected = "owned" if op == "move" else "mutable"
    if kind(a) == "shared" and kind(b) == expected:
        return "shared to " + expected
    return "review " + str(kind(a)) + " to " + str(kind(b))


def check(item):
    key, fn, label, tag, how, want, why, reply, copy = item
    f, i, x, op = key
    ins = ask.OPS[op].format(x)
    result = dict(question=key, body=fn, claim=tag, how=how, insertion=ins)
    lines = Path(f).read_text().rstrip("\n").split("\n")
    for name, text in (
        ("before", "\n".join(lines) + "\n"),
        ("after", ask.put(lines, i - 1, ins)),
    ):
        errors, mirs = compiler(text)
        if errors:
            return dict(result, verdict="compiler failure", errors=errors)
        result[name] = field(mirs, fn, x)
    a, b = result["before"], result["after"]
    if tag != "Borrowed" or how != "Shared":
        return dict(result, verdict="review another limit")
    assert compare(a, a, op).startswith("review")
    return dict(result, verdict=compare(a, b, op))


with gzip.open(results / "permissions.jsonl.gz") as f:
    queries = [q for q in map(json.loads, f) if q[6] == "accepted despite limit"]
with ThreadPoolExecutor(workers) as t:
    trials = list(t.map(check, queries))
totals = collections.Counter(x["verdict"] for x in trials)
print(
    results.name,
    "raw acceptances",
    len(trials),
    "sources",
    len({q[0][0] for q in queries}),
    dict(totals),
)
dest.write_text(
    json.dumps(
        dict(totals=totals, questions=trials, controls=fixed_capture()), indent=1
    )
    + "\n"
)
