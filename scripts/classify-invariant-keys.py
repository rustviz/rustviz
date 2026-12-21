#!/usr/bin/env python3
"""Bucket invariant keys by mechanism (#1966 round 67).

Usage: classify-invariant-keys.py KEYS.tsv FACTS_DIR OUT_PREFIX [FIXTURE_DIR]

KEYS.tsv is the comparison `compile_audit.py` writes (status, fixture,
check, diagnostics, source); only `*-only` rows of this renderer are read.
FACTS_DIR holds one RV3_FACTS dump per fixture, named like the fixture with
`/` replaced by `_` (`.json`). For every diagnostic item it records the
column, the row, the leg (trunk or arm), whether the facts have a place for
the column, a trunk cell at the row and a cell on a region (arm) path, and
buckets it:

- M3  the column has no fact place (statics, parameter fields, ...);
- M2  a mark whose event the facts put on another row of the same column
      (by-value closure captures, break-edge storage ends, releases that
      belong to an iterator or another holder);
- M4  a move or exit summary followed by a line where the fact row records
      a partial move;
- M1  the column has a place and is drawn unforked (a trunk stroke or
      dot) on a row inside a conditional or loop region, or on the row
      that leaves it: the region's rows are observed only on its arm
      paths, so a column that doesn't fork there has no trunk cell;
- other.

A key takes the bucket most of its items have (ties: M2, M3, M4, M1).
Writes OUT_PREFIX-items.tsv, OUT_PREFIX-keys.tsv and OUT_PREFIX-summary.md.
"""
import collections, json, os, re, sys

ITEM = re.compile(r"^(?P<col>.+?)@L(?P<a>\d+)(?:-(?P<b>\d+))?:(?P<kind>[a-z_]+):(?P<event>[A-Za-z_+#0-9/]+)")
PRIORITY = ["M2", "M3", "M4", "M1", "other"]

KEYWORD = re.compile(r"\b(if|match|loop|while|for)\b")

def regions(src):
    """(first, last) source lines of each conditional / loop, from the
    keyword to the `}` of its last block (an `if`'s `else` chain included).
    Strings and comments are blanked first."""
    text = re.sub(r'//[^\n]*', lambda m: " " * len(m.group(0)), src)
    text = re.sub(r'"(?:\\.|[^"\\])*"', lambda m: re.sub(r"[^\n]", " ", m.group(0)), text)
    line_of = lambda i: text.count("\n", 0, i) + 1
    def close(i):
        depth = 0
        for j in range(i, len(text)):
            if text[j] == "{": depth += 1
            elif text[j] == "}":
                depth -= 1
                if depth == 0: return j
        return None
    out = []
    for m in KEYWORD.finditer(text):
        i = text.find("{", m.end())
        if i < 0: continue
        if text[m.end():i].count(";"): continue
        j = close(i)
        if j is None: continue
        while True:
            rest = text[j + 1:].lstrip()
            if not rest.startswith("else"): break
            k = text.find("{", j + 1)
            jj = close(k) if k >= 0 else None
            if jj is None: break
            j = jj
        out.append((line_of(m.start()), line_of(j)))
    return out

def load_facts(path):
    try:
        return json.load(open(path))
    except (OSError, ValueError):
        return None

def body_at(facts, row):
    best = None
    for b in facts.get("bodies", []):
        if b["first_line"] <= row <= b["last_line"]:
            if best is None or b["last_line"] - b["first_line"] < best["last_line"] - best["first_line"]:
                best = b
    return best

def names(body):
    out = {c["name"] for c in body.get("columns", [])}
    out |= {v["name"] for v in body.get("vars", [])}
    return out

def has_place(facts, col):
    for b in facts.get("bodies", []):
        ns = names(b)
        if col in ns or col.split(".")[0] in ns and any(n.startswith(col.split(".")[0] + ".") or n == col for n in ns):
            return True
    return False

def rows_of(body):
    return {r["line"]: r for r in body.get("rows", [])}

def trunk_cell(rows, row, col):
    r = rows.get(row)
    return r is not None and col in (r.get("state") or {})

def region_cell(rows, row, col):
    """A cell for the column on some arm path at or before the row, or on
    the row itself when the row is observed on an arm."""
    for line in sorted(rows):
        if line > row:
            break
        for arm in rows[line].get("arms") or []:
            if col in (arm.get("state") or {}):
                return True
    return False

def alive_around(rows, row, col):
    before = [l for l in rows if l < row and col in (rows[l].get("state") or {})
              and rows[l]["state"][col] in ("own", "partly", "maybe")]
    after = [l for l in rows if l > row and col in (rows[l].get("state") or {})]
    return bool(before) and bool(after)

EVENT_FACTS = {
    "move": ("Move", "path"),
    "owner_go_out_of_scope": ("ScopeEnd/Drop", "path"),
    "ref_go_out_of_scope": ("ScopeEnd/Drop", "path"),
    "owner_drop_at_reassign": ("Drop", "path"),
    "static_die": ("BorrowEnd/HoldEnd", "holder"),
    "mutable_die": ("BorrowEnd/HoldEnd", "holder"),
    "static_reacquire": ("BorrowEnd", "lender"),
    "mutable_reacquire": ("BorrowEnd", "lender"),
}

def fact_rows(body, col, kinds, field):
    out = set()
    for r in body.get("rows", []):
        for f in r.get("facts", []):
            if f.get("ev") not in kinds.split("/"):
                continue
            v = f.get(field)
            if v == col or isinstance(v, str) and v.lstrip("*") == col:
                out.add(r["line"])
            # A release names the places it ends (`end_places`): a reborrow's
            # end gives the parent its reference back on that row.
            elif field == "holder" and any(p.get("name") == col for p in f.get("end_places") or []):
                out.add(r["line"])
    return out

def classify(facts, check, item, text, spans):
    m = ITEM.match(item)
    if not m:
        return None
    col = m["col"]
    a, b = int(m["a"]), int(m["b"] or m["a"])
    kind, event = m["kind"], m["event"]
    leg = "arm" if kind == "branch_line" else "trunk"
    row = b if check == "line-ends-nowhere" else a
    rec = dict(column=col, row=row, leg=leg, kind=kind, event=event, place=False, trunk=False, region=False, why="", sub="")
    if facts is None:
        rec.update(bucket="other", why="no facts dump")
        return rec
    rec["place"] = has_place(facts, col)
    body = body_at(facts, row)
    rows = rows_of(body) if body else {}
    rec["trunk"] = trunk_cell(rows, row, col)
    rec["region"] = region_cell(rows, row, col)
    if not rec["place"]:
        rec.update(bucket="M3", why="no fact place for the column")
        return rec
    # A by-value capture into a closure: its move is drawn at the
    # closure's head, its fact row was the expression's end.
    if kind == "dot" and "move" in event.split("+") and ("closure" in text or "captured" in text) \
            and body and row not in fact_rows(body, col, "Move", "path"):
        rec.update(bucket="M2", why="by-value closure capture", sub="M2 closure capture")
        return rec
    # A summary of what a block / loop exit leaves (no MIR occurrence of its
    # own, drawn at the region's end): a join presentation, not a misplaced
    # mark. Filed with the region rows (M1).
    summary = any(p in text for p in ("may have been moved", "was moved before the", "can end with", "moved on every path"))
    if kind == "dot" and summary and check != "line-after-column-ends":
        rec.update(bucket="M1", why="exit summary at the region's end", sub="M1 exit summary")
        return rec
    if kind == "dot" and body:
        # A dot is misplaced only if none of its events has its fact on the
        # dot's row.
        def fact_here(ev):
            ev = ev.split("#")[0]
            if ev not in EVENT_FACTS: return False
            kinds, field = EVENT_FACTS[ev]
            return row in fact_rows(body, col, kinds, field)
        if any(fact_here(ev) for ev in event.split("+")):
            events_checked = []
        else:
            events_checked = event.split("+")
        for ev in events_checked:
            ev = ev.split("#")[0]
            if ev not in EVENT_FACTS:
                continue
            kinds, field = EVENT_FACTS[ev]
            at = fact_rows(body, col, kinds, field)
            if at and row not in at and any(abs(l - row) <= 3 for l in at) and not summary:
                near = sorted(at, key=lambda l: abs(l - row))[0]
                fork = bool((rows.get(near) or {}).get("arms")) and near < row
                sub = ("M2 scrutinee temporary (D7)" if "temporary tuple" in text or "temporary value" in text
                       or fork and ev == "move"
                       else "M2 release" if "die" in ev or "reacquire" in ev
                       else "M2 scope end" if "scope" in ev or "drop" in ev
                       else "M2 move")
                rec.update(bucket="M2", why=f"{ev} fact on L{sorted(at, key=lambda l: abs(l-row))[0]}, mark on L{row}", sub=sub)
                return rec
    events = {e.split("#")[0] for e in event.split("+")}
    if check == "line-after-column-ends" and kind == "dot" and events & {"move", "loop_exit_move"}:
        st = (rows.get(row) or {}).get("state") or {}
        # A row-wide "own" can be a new value stored after a whole move
        # on the same row, or a value from a different path. "Maybe"
        # alone doesn't identify a partial move, either.
        if st.get(col) == "partly":
            rec.update(bucket="M4", why=f"facts: {col} partly moved on L{row}")
            return rec
    inside = [r for r in spans if r[0] <= row <= r[1] + 1]
    if leg == "trunk" and inside:
        first, last = min(inside, key=lambda r: r[1] - r[0])
        rec.update(bucket="M1", why=f"unforked {kind} in the region L{first}-{last}")
        return rec
    if not rec["trunk"] and (rec["region"] or alive_around(rows, row, col)):
        rec.update(bucket="M1", why="alive around the row, no trunk cell")
        return rec
    # The rest, by what is drawn there (for the report's sub-buckets).
    if leg == "arm":
        sub = "arm leg endpoint (fork / join diagonal)"
    elif "." in col:
        sub = "field column"
    elif events & {"static_die", "mutable_die", "ref_go_out_of_scope", "static_reacquire", "mutable_reacquire"}:
        sub = "reference release / end on a dead column"
    elif events & {"move", "duplicate"}:
        sub = "move or copy on a dead column"
    elif kind in ("line", "bracket"):
        sub = "trunk stroke endpoint outside any region"
    else:
        sub = "other"
    rec.update(bucket="other", why=sub)
    return rec

def main():
    keys_tsv, facts_dir, out = sys.argv[1:4]
    src_dir = sys.argv[4] if len(sys.argv) > 4 else "rustviz-plugin/tests"
    items_out, keys_out = [], []
    recs_of = {}
    cache = {}
    for line in open(keys_tsv):
        f = line.rstrip("\n").split("\t")
        if len(f) < 4 or not f[0].endswith("-only") or f[0].startswith("rv3") or f[0] == "status":
            continue
        status, fixture, check, diag = f[:4]
        if fixture not in cache:
            cache[fixture] = load_facts(os.path.join(facts_dir, fixture.replace("/", "_") + ".json"))
        facts = cache[fixture]
        if fixture + "#src" not in cache:
            try: cache[fixture + "#src"] = regions(open(os.path.join(src_dir, fixture + ".rs")).read())
            except OSError: cache[fixture + "#src"] = []
        spans = cache[fixture + "#src"]
        recs = []
        for part in diag.split(" | "):
            item = part.split(": ")[0].split(" at (")[0].strip()
            rec = classify(facts, check, item, part, spans)
            if rec:
                recs.append(rec)
                items_out.append((fixture, check, rec))
        recs_of[(fixture, check)] = recs
        if recs:
            counts = collections.Counter(r["bucket"] for r in recs)
            top = max(counts.values())
            bucket = next(b for b in PRIORITY if counts.get(b) == top)
        else:
            bucket, counts = "other", collections.Counter()
        shown = next((r for r in recs if r["bucket"] == bucket), recs[0] if recs else None)
        keys_out.append((fixture, check, bucket, shown, dict(counts)))
    with open(out + "-items.tsv", "w") as fh:
        fh.write("fixture\tcheck\tbucket\tcolumn\trow\tleg\tplace\ttrunk_cell\tregion_cell\tevent\twhy\tsub\n")
        for fixture, check, r in items_out:
            fh.write(f"{fixture}\t{check}\t{r['bucket']}\t{r['column']}\t{r['row']}\t{r['leg']}\t{int(r['place'])}\t{int(r['trunk'])}\t{int(r['region'])}\t{r['kind']}:{r['event']}\t{r['why']}\t{r['sub']}\n")
    with open(out + "-keys.tsv", "w") as fh:
        fh.write("fixture\tcheck\tbucket\titem_buckets\tfirst_column\tfirst_row\tfirst_leg\n")
        for fixture, check, bucket, r, counts in keys_out:
            fh.write(f"{fixture}\t{check}\t{bucket}\t{counts}\t{r['column'] if r else ''}\t{r['row'] if r else ''}\t{r['leg'] if r else ''}\n")
    by = collections.defaultdict(list)
    for k in keys_out:
        by[k[2]].append(k)
    item_counts = collections.Counter(r["bucket"] for _, _, r in items_out)
    with open(out + "-summary.md", "w") as fh:
        fh.write(f"{len(keys_out)} keys, {len(items_out)} diagnostic items\n\n| Bucket | Keys | Items |\n|---|---:|---:|\n")
        for b in PRIORITY:
            fh.write(f"| {b} | {len(by[b])} | {item_counts.get(b, 0)} |\n")
        subs = collections.Counter(r["why"] for _, _, r in items_out if r["bucket"] == "other")
        fh.write("\nOther, by item: " + ", ".join(f"{w}: {n}" for w, n in subs.most_common()) + "\n")
        m2 = collections.Counter(r["sub"] for _, _, r in items_out if r["sub"])
        fh.write("\nSub-buckets, by item: " + ", ".join(f"{w}: {n}" for w, n in m2.most_common()) + "\n")
        m2keys = collections.Counter(next((r["sub"] for r in recs_of[(f, c)] if r["bucket"] == b and r["sub"]), "") for f, c, b, _, _ in keys_out if b in ("M2", "M1"))
        fh.write("\nM1/M2 keys by sub-bucket: " + ", ".join(f"{w or '(rule)'}: {n}" for w, n in m2keys.most_common()) + "\n")
        for b in PRIORITY:
            fh.write(f"\n## {b}\n\nBy check: {dict(collections.Counter(k[1] for k in by[b]))}\n\n")
            for fixture, check, _, r, _ in by[b][:3]:
                if r:
                    fh.write(f"- `{fixture}` {check}: `{r['column']}` L{r['row']} ({r['leg']}; place {int(r['place'])}, trunk {int(r['trunk'])}, region {int(r['region'])}): {r['why']}\n")
    print(open(out + "-summary.md").read().split("\n## ")[0])

if __name__ == "__main__":
    main()
