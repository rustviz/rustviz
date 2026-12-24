"""Use rustc itself to distinguish a possible move from an uninitialized value.

Move data is collected on the borrow checker's edges, including those
of alternatives that cannot run. Confirm with a direct read in a new
copy. Do not make a "no value yet" caption pass on evidence of a move.
"""

import functools, json, os, re, subprocess, tempfile
from pathlib import Path
from evidence import has, simple, prefix

title = "possible move through alternatives"


@functools.lru_cache(maxsize=256)
def diagnostics(src):
    with tempfile.TemporaryDirectory() as d:
        r = subprocess.run(
            [
                str(Path(os.environ["TC"]) / "bin/rustc"),
                "-",
                "--edition=2024",
                "--crate-name=pattern",
                "--crate-type=lib",
                "--emit=metadata",
                "--error-format=json",
                "-o",
                "p.rmeta",
            ],
            input=src,
            cwd=d,
            capture_output=True,
            timeout=60,
        )
    assert r.returncode in (0, 1), r.stderr[:600]
    return r.returncode, [
        e
        for line in r.stderr.splitlines()
        if line.startswith(b"{")
        and (e := json.loads(line))["level"] == "error"
        and e.get("spans")
    ]


def read(src, line, name):
    if not re.fullmatch(r"(?:r#)?[a-zA-Z_]\w*(?:\.(?:(?:r#)?[a-zA-Z_]\w*|[0-9]+))*", name):
        return
    lines = src.splitlines(keepends=True)
    if not 1 <= line < len(lines):
        return
    at = sum(map(len, lines[:line]))
    edit = ("let _ = &" + name + "; ").encode()
    original, _ = diagnostics(src)
    if original:
        return
    status, errors = diagnostics(src[:at] + edit + src[at:])
    if not status:
        return
    for e in errors:
        if (e.get("code") or {}).get("code") != "E0382":
            continue
        if not any(
            s["is_primary"] and at <= s["byte_start"] < at + len(edit) for s in e["spans"]
        ):
            continue
        cause = [
            [s["byte_start"], s["byte_end"]]
            for s in e["spans"]
            if s["byte_end"] <= at
            and not s["is_primary"]
            and "moved here" in (s.get("label") or "")
        ]
        if cause:
            return dict(
                code="E0382", message=e["message"], moves=cause, edit=[line + 1, edit.decode()]
            )


def alternatives(b, place, row):
    # Two different moved operands assigned to one binding by alternative
    # blocks with an identical successor. Use checked, not just real, MIR.
    def checked(e):
        bl = b.next_block[e["at"][0]]
        return bl["checked"] and not bl["cleanup"]

    possible = []
    for e in b.events:
        if (
            e["k"] != "Move"
            or not e["move_out"]
            or e["copy_type"]
            or not checked(e)
            or b.line(e["at"]) > row
        ):
            continue
        here = b.by_point[tuple(e["at"])]
        stores = [op for op in here if op["k"] == "Assignment" and op["op"] == "Use"]
        if len(stores) != 1:
            continue
        s = stores[0]["place"]
        if s["projection"] or not b.variable(s).get("names"):
            continue
        bs = b.next_block[e["at"][0]]["checked_targets"]
        if len(bs) == 1:
            possible.append((e, s, bs[0]))
    for e, store, via in possible:
        if e["place"] != place:
            continue
        for f, to, join in possible:
            if store != to or via != join or f["place"] == place or e["at"][0] == f["at"][0]:
                continue
            # The other way must leave this very field undisturbed.
            if any(
                q["k"] in ("Move", "CallResult", "Assignment")
                and (prefix(q["place"], place) or prefix(place, q["place"]))
                and q["at"][0] == f["at"][0]
                for q in b.events
            ):
                continue
            yield e, f, via


def named_tuple(b, v, fields, row, cause, text):
    # Some destructuring patterns have no source name for the storage.
    # Restrict this edit to a tuple of plain names on the statement's
    # row, with the binding preceding it. First compile the edit alone.
    if v["user"] or v["arg"] or v.get("names"):
        return
    l, r = v["source"]["callsite"]
    orig = b.src[l:r]
    bol = b.src.rfind(b"\n", 0, l) + 1
    if not bol <= cause[0] < cause[1] < l:
        return
    if not re.fullmatch(rb"\(\s*\w+\s*(?:,\s*\w+\s*)+,?\)", orig):
        return
    if any(c in orig for c in (b"\r", b"\n")):
        return
    expected = "the temporary " + simple(v["ty"])
    for f in fields:
        expected = "field " + f + " of " + expected
    if text != expected:
        return
    name = b"__probe_storage"
    if name in b.src or diagnostics(b.src)[0]:
        return
    decl = b"let " + name + b" = " + orig + b"; "
    named = b.src[:bol] + decl + b.src[bol:l] + name + b.src[r:]
    diag = read(named, row, ".".join([name.decode(), *fields]))
    if not diag or [x + len(decl) for x in cause] not in diag["moves"]:
        return
    diag["naming"] = dict(declaration=decl.decode(), start=bol, replace=[l, r, name.decode()])
    return diag


def proof_of_move(x, what):
    b = x.b
    p = what.get("place")
    if not p or not has(x.start, b.id, p) or not b.variable(p):
        return
    v = b.variable(p)
    base = what.get("var")
    if base and not any(
        n["name"] == base and not n["place"]["projection"] for n in v.get("names", [])
    ):
        return
    for e, f, join in alternatives(b, p, x.row):
        if not all(isinstance(k, dict) and "field" in k for k in p["projection"]):
            continue
        if any(name is None for name in e["fields"]):
            continue
        cause = b.site(e["at"])["callsite"]
        if base:
            path = ".".join([base, *e["fields"]])
            if what["text"] != path:
                continue
            diag = read(b.src, x.row, path)
            if not diag or cause not in diag["moves"]:
                continue
        else:
            diag = named_tuple(b, v, e["fields"], x.row, cause, what["text"])
            if not diag:
                continue
        return dict(
            body=b.id,
            field=p,
            moved=e["at"],
            line=b.line(e["at"]),
            other=f["at"],
            join=join,
            imaginary=not b.active(e["at"]),
            read=diag,
        )


def revision(x):
    # A wrong reason on *both* sides. A corrected claim is a positive
    # control only. Keep the original question in the review population.
    if x.group != "state at insertion on line" or x.tag != "MayLack" or x.value.get("surely"):
        return
    w = x.value["what"]
    proof = proof_of_move(x, w)
    if not proof:
        return
    replacement = dict(what=[w], lines=[proof["line"]], may=True, until_new=False, whole=None)
    return x.change(tag="MovedOut", value=replacement), proof


def prove(x):
    if x.group != "state at insertion on line" or x.tag != "MovedOut":
        return
    v = x.value
    if not v["may"] or v.get("until_new") or v.get("whole") or len(v["what"]) != 1:
        return
    proof = proof_of_move(x, v["what"][0])
    if proof and [proof["line"]] == v["lines"]:
        return proof


def plant(x, proof):
    w = x.value["what"][0]
    yield "no value yet", x.change(
        tag="MayLack", value=dict(what=w, ways=["Value"], surely=False)
    )
    yield "moved on every way", x.with_value(may=False)
    yield "wrong move line", x.with_value(lines=[0])
    yield "wrong field", x.with_value(what=[dict(w, place=dict(local=0, projection=[]))])
    yield "wrong written projection", x.with_value(what=[dict(w, text=w["text"] + ".1")])
    yield "wrong insertion", x.shift()
