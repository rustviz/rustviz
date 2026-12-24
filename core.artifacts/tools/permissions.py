"""Reverse the question. Which uses actually forbidden by a line compile?

Use the subject of the sentence. Rebinding r is a different test from
writing *r. Passing an object by value is a move only if it isn't Copy.
Inputs are the untouched insertion archive and a separate HIR identity
probe. Compile missing uses and the Copy control with the same ask.py.
"""

from collections import defaultdict, Counter
from concurrent.futures import ThreadPoolExecutor, ProcessPoolExecutor
from pathlib import Path
import json, gzip, os, sys, tempfile, importlib.util, subprocess, re

ask, run, markers, archive, extra, cache = map(Path, sys.argv[1:7])
workers = int(os.environ["STEVEDORE_THREADS"])
OPS = ("read", "mut", "assign", "move")
STATE = ("MovedOut", "NoValue", "Borrowed", "Reserved", "Guard")
subject_pattern = re.compile(r"(?:r#)?[^\W\d]\w*(?:\.(?:\w+|r#\w+))*")


def subject(n):
    x = n["text"]
    depth = 0
    while x.startswith("what ") and x.endswith(" points to"):
        depth += 1
        x = x[5:-10]
    if subject_pattern.fullmatch(x):
        return "*" * depth + x


def expects(tag, c):
    if tag == "Borrowed":
        return dict(read=c["how"] == "Shared", mut=False, move=False, assign=False)
    if tag in ("MovedOut", "NoValue"):
        # Rust allows initializing a value that is not there yet.
        return dict(read=False, mut=False, move=False)
    if tag == "Reserved":
        return dict(read=True, mut=False, move=False, assign=False)
    if tag == "Guard":
        return dict(mut=False, assign=False)
    raise AssertionError(tag)


def collect(item):
    f = item["program"]
    lookup = (markers / "states" / (f + ".json")).with_suffix(".lookup")
    path = run / "tables" / (f + ".json")
    by = Counter()
    pending = []
    if not path.exists():
        return {"page missing": 1}, pending
    ids = (
        {(fn, row, v): decl for fn, row, v, decl in json.loads(lookup.read_bytes())}
        if lookup.exists()
        else {}
    )
    for b in json.loads(path.read_bytes())["bodies"]:
        fn = b["name"]
        for a, z, s, label, _, n, e, flags, caption, edges in b["positions"]:
            claim = caption["claim"] if caption else {}
            if not isinstance(claim, dict):
                continue
            tag = next(iter(claim), "")
            if tag not in STATE:
                continue
            by["pieces " + tag] += 1
            c = claim[tag]
            root = label.partition(".")[0]
            what = c.get("whole") or c["what"]
            if isinstance(what, list):
                if len(what) != 1:
                    by["several subjects"] += 1
                    continue
                [what] = what
            expr = subject(what)
            if not expr:
                by["no written subject " + tag] += 1
                continue
            if expr.lstrip("*").partition(".")[0] != root:
                by["another subject " + tag] += 1
                continue
            expectation = expects(tag, c)
            tested = 0
            for i in range(a + 1, z + 1):
                line = item.get("lines", {}).get(str(i))
                if not line:
                    by["no insertion row"] += 1
                    continue
                if line["unreachable"]:
                    by["unreachable warning"] += 1
                    continue
                got = ids.get((fn, i, root))
                if not got:
                    by["unresolved name or other body"] += 1
                    continue
                if got != b["bindings"].get(str(s)):
                    by["different declaration"] += 1
                    continue
                tested += 1
                for op, want in expectation.items():
                    name = (f, i, expr, op)
                    reply = line["vars"].get(expr, {}).get(op)
                    pending.append((name, want, fn, label, tag, c.get("how"), reply))
            if tested:
                by["checked pieces " + tag] += 1
    return by, pending


def compile_one(key):
    file, row, expr, op = key
    lines = Path(file).read_text().rstrip("\n").split("\n")
    text = (
        "fn __rv_requires_copy<T: Copy>(_: &T) {} __rv_requires_copy(&" + expr + ");"
        if op == "Copy"
        else driver.OPS[op].format(expr)
    )
    with tempfile.TemporaryDirectory() as home:
        try:
            ok, msgs = driver.rustc(home, driver.put(lines, row - 1, text))
            errors = [] if ok else driver.errors(msgs, row, len(text) + 1)
            if ok or errors:
                return key, errors
            why = "no primary diagnostic"
        except (RuntimeError, OSError, subprocess.TimeoutExpired) as err:
            why = str(err)
    return key, [[None, "missing", why[:150], []]]


def grade(op, want, reply, copy):
    if not reply:
        if want:
            return "read allowed"
        if op == "move" and copy == []:
            return "passed a Copy value"
        return "accepted despite limit"
    if any(r[1] == "missing" for r in reply):
        return "compiler failed"
    errors = {r[0] for r in reply if r[1] == "here"}
    if not errors:
        return "error elsewhere"
    if want:
        return "read refused"
    if errors.intersection(
        {
            "E0500",
            "E0501",
            "E0502",
            "E0503",
            "E0505",
            "E0506",
            "E0499",
            "E0524",
            "E0381",
            "E0382",
            "E0510",
        }
    ):
        return "refused here"
    return "other refusal"


if __name__ == "__main__":
    spec = importlib.util.spec_from_file_location("ask", ask)
    driver = importlib.util.module_from_spec(spec)
    argv = sys.argv
    sys.argv = [str(ask), ".", str(run), str(workers)]
    spec.loader.exec_module(driver)
    sys.argv = argv
    queries = []
    totals = Counter()
    pages = defaultdict(set)

    def note(k, f, n=1):
        totals[k] += n
        pages[k].add(f)

    with gzip.open(archive, "rt") as f:
        inputs = list(map(json.loads, f))
    with ProcessPoolExecutor(workers) as pool:
        for item, (by, jobs) in zip(
            inputs, pool.map(collect, inputs, chunksize=8), strict=True
        ):
            for name, n in by.items():
                note(name, item["program"], n)
            queries.extend(jobs)
    known = {}
    for path in [extra, cache]:
        if path.exists():
            for key, result in map(json.loads, path.open()):
                known[tuple(key)] = result
    for k, want, fn, label, tag, how, reply in queries:
        if reply is not None:
            known[k] = reply

    def ask_more(keys):
        pending = sorted(set(keys) - known.keys())
        print(run.name, len(queries), "questions, compiling", len(pending), flush=True)
        with ThreadPoolExecutor(workers) as pool, cache.open("a") as save:
            for k, errs in pool.map(compile_one, pending):
                if not any(pos == "missing" for _, pos, *_ in errs):
                    print(json.dumps((k, errs)), file=save, flush=True)
                known[k] = errs

    ask_more(k for k, *_ in queries)
    ask_more((*k[:-1], "Copy") for k, *_ in queries if k[-1] == "move" and not known[k])
    diagnostics = defaultdict(list)
    examples = {}
    trials = []
    for key, want, fn, label, tag, how, _ in queries:
        f, row, x, op = key
        reply = known[key]
        copy = known.get((*key[:-1], "Copy"))
        why = grade(op, want, reply, copy)
        note("questions", f)
        note(why, f)
        note(why + " " + op, f)
        note(why + " " + tag + " " + (how or "-") + " " + op, f)
        if not want and why == "refused here":
            # Make the originally forbidden use compile. The check must
            # reject the contradiction, including for a move of a non-Copy.
            assert grade(op, want, [], None) == "accepted despite limit"
            note("caught accepted " + op, f)
        item = [key, fn, label, tag, how, want, why, reply, copy]
        if tag == "Guard" or (tag == "Borrowed" and how == "Shared"):
            codes = sorted({str(x[0]) for x in reply if x[1] == "here"})
            category = "/".join([tag, op, why, "+".join(codes)])
            diagnostics[category].append(item)
        examples.setdefault(why + " " + op, item)
        if why not in ("refused here", "read allowed"):
            trials.append(item)
    summary = {k: [n, len(pages[k])] for k, n in sorted(totals.items())}
    (run / "shared-guard.json").write_text(
        json.dumps({k:[len(v),len({x[0][0] for x in v})] for k,v in sorted(diagnostics.items())},indent=2)+"\n"
    )
    (run / "shared-guard.json.gz").write_bytes(
        gzip.compress(json.dumps(diagnostics,ensure_ascii=False).encode(),mtime=0)
    )
    report = dict(counts=summary, examples=examples)
    (run / "permissions.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=1) + "\n"
    )
    (run / "permissions.jsonl.gz").write_bytes(
        gzip.compress(
            (
                "".join(json.dumps(t, ensure_ascii=False) + "\n" for t in trials)
            ).encode(),
            mtime=0,
        )
    )
    print(
        run.name,
        "reverse questions/programs",
        {
            k: summary.get(k, [0, 0])
            for k in (
                "questions",
                "refused here",
                "read allowed",
                "accepted despite limit",
                "read refused",
                "passed a Copy value",
                "other refusal",
                "error elsewhere",
                "compiler failed",
            )
        },
    )
