#!/usr/bin/env python3
"""Clause coverage for the single-source drawing (#1966, round A2).

Usage: annotation-coverage.py SURVEY_DIR OUT_PREFIX

SURVEY_DIR is a survey render made with RV3_ANNOTATION_CENSUS=1: `svg/`
holds every fixture's timeline SVG and `census.tsv` the plugin's census
lines (fixture, then the line):

  RV3_ANN  fn line place kind hir event ingredients   (annotations.rs)
  RV3_EFF  fn line column kind hir ancestors           (fact effects)
  RV3_ANN_NOHIR fn line effects                       (no expression)

Every tooltip clause in today's SVGs is classified by whether the
single-source renderer can reproduce it:

  model boundary      fork, join, branch result, declaration, parameter
                      entry: a DrawModel boundary on its own
  fact + template     a fact effect of the place and kind on the clause's
                      row, and no syntax-only ingredient: hover_messages's
                      sentence over the fact's fields
  fact + annotation   a fact effect on the row and an annotation whose key
                      (place, HIR id, kind) is that effect's, looked up from
                      the effect's expression outward to its statement
  parent fact + template  a field column whose struct has the effect
  note on boundary    a note (no effect of its own) with an annotation, on
                      a row where the place has a boundary
  cell template       a stroke or bracket: the interval's cell state
  walk label          a column header or function label (the walk keeps
                      column registration and labels in phase one)
  -- at risk / lost --
  ambiguous key       the annotation's key names several effects (or
                      several annotations name one effect)
  unkeyed annotation  an effect on the row and an annotation on the row,
                      but no HIR id in common: the clause would be dropped
  effect elsewhere    the fact effect is on another row: the boundary moves
                      (a changed drawing, judged, not a silent loss)
  no fact effect      no fact effect of the place and kind in the fixture
  note without boundary

The last four are the clauses that would be lost or moved.
Writes OUT_PREFIX-clauses.tsv and OUT_PREFIX-summary.md.
"""
import collections, html, os, re, sys

STRUCTURAL = {"branch", "branch_join", "branch_result", "declare", "init_ref_param"}
NOTES = {"tied_param_note", "dead_loan_note", "chain_fail_use", "chain_fail_assign", "skipped_exit",
         "skipped_assignment", "loop_maybe_init", "loop_exit_kept", "resliced_in_place"}
KINDS = {  # dot event -> fact effect kinds (annotations.rs EffectKind, mutability dropped)
    "move": {"Move"}, "loop_exit_move": {"Move"}, "or_alt_move": {"Move"}, "loop_partial_move": {"Move"},
    "scrutinee_transfer": {"Move", "Copy"}, "copy": {"Copy", "Init"}, "duplicate": {"Copy"},
    "acquire": {"Init"}, "static_lend": {"Lend"}, "mutable_lend": {"Lend"}, "or_alt_lend": {"Lend"},
    "lent_with_parent": {"Lend"}, "pass_by_static_reference": {"Lend"}, "pass_by_mutable_reference": {"Lend"},
    "static_borrow": {"Borrow"}, "mutable_borrow": {"Borrow"}, "or_alt_borrow": {"Borrow", "Lend"},
    "static_reacquire": {"Release"}, "mutable_reacquire": {"Release"},
    "static_die": {"HolderEnd"}, "mutable_die": {"HolderEnd"},
    "owner_go_out_of_scope": {"ScopeEnd", "Drop"}, "ref_go_out_of_scope": {"ScopeEnd", "Drop"},
    "owner_drop_at_reassign": {"Drop"}, "owner_drop_if_try_returns": {"Drop"}, "owner_drop_unless_returned": {"Drop"},
    "owner_drop_unless_break_value": {"Drop"}, "reassign_empty": {"Drop"}, "reassign_no_drop": {"Drop"},
    "pass_rest_drop": {"Drop"}, "manually_drop_by_hand": {"Drop"},
    "temporary_drop": {"TempDrop"}, "tuple_temp_drop": {"TempDrop"}, "loop_iterator_drop": {"TempDrop"},
    "closure_call": {"Call", "Move", "Lend"},
}
LOST = ("ambiguous key", "unkeyed annotation", "effect elsewhere", "no fact effect", "note without boundary")

def base_kind(k):
    return k.split(" ")[0].split("{")[0]

def load_census(path):
    ann, eff, nohir = collections.defaultdict(list), collections.defaultdict(list), collections.Counter()
    for line in open(path):
        f = line.rstrip("\n").split("\t")
        if len(f) < 2: continue
        fx = f[0][:-3]
        if f[1] == "RV3_ANN" and len(f) >= 9:
            ann[fx].append(dict(fn=f[2], line=int(f[3]), place=f[4], kind=base_kind(f[5]), hir=f[6], event=f[7], ing=f[8]))
        elif f[1] == "RV3_EFF" and len(f) >= 7:
            eff[fx].append(dict(fn=f[2], line=int(f[3]), place=f[4], kind=base_kind(f[5]), hir=f[6],
                                ancestors=(f[7].split(",") if len(f) > 7 and f[7] else [f[6]])))
        elif f[1] == "RV3_ANN_NOHIR":
            nohir[fx] += 1
    return ann, eff, nohir

# A tag with quoted attributes; a value can hold `>` (arrow IDs `a->b`).
TAG = re.compile(r'<(\w+)((?:\s+[\w:-]+="[^"]*")*)\s*/?>')
KINDS_DRAWN = {"dot", "line", "branch_line", "bracket", "arrow", "stop_bar", "header", "fn"}
ATTR = lambda name, tag: (m.group(1) if (m := re.search(r"\s" + name + r"=\"([^\"]*)\"", tag)) else None)

def clauses(svg_text):
    """Every tooltip in the SVG, split into clauses. Yields the element
    kind (None for a tooltip on an unclassified element)."""
    for m in TAG.finditer(svg_text):
        tag = m.group(2)
        tip = ATTR("data-tooltip-text", tag)
        if not tip: continue
        kind = ATTR("data-rv-kind", tag)
        kind = kind if kind in KINDS_DRAWN else None
        text = re.sub(r"<[^>]*>", "", html.unescape(tip)).strip()
        parts = [p.strip() for p in text.split("•") if p.strip()] or [text]
        var, line = ATTR("data-rv-var", tag), ATTR("data-rv-line", tag)
        if kind == "arrow":
            var = (var, ATTR("data-rv-to", tag))
        events = (ATTR("data-rv-event", tag) or "").split()
        for i, part in enumerate(parts):
            ev = [events[i]] if len(events) == len(parts) else events
            yield kind, var, int(line) if line and line.isdigit() else None, ev, part

def classify(kind, var, row, events, ann, eff):
    if kind in ("line", "branch_line", "bracket", "stop_bar"):
        return "cell template", ""
    if kind in ("header", "fn"):
        return "walk label", ""
    if kind is None:
        return "unclassified element", ""
    if kind == "arrow":
        # An arrow is the effect seen from both ends: classify it as a dot
        # of either end (a call result is named `f()` by the facts).
        ends = [v for v in var if v] + [v + "()" for v in var if v]
        results = [classify("dot", v, row, events, ann, eff) for v in ends]
        order = ["fact + annotation", "fact + template", "parent fact + template", "model boundary", "note on boundary",
                 "ambiguous key", "unkeyed annotation", "effect elsewhere", "note without boundary", "no fact effect"]
        return min(results, key=lambda r: order.index(r[0]) if r[0] in order else len(order))
    evs = set(events)
    if evs and evs <= STRUCTURAL:
        return "model boundary", ""
    if evs and evs <= NOTES:
        mine = [a for a in ann if a["place"] == var and a["line"] == row and a["kind"] == "Note"]
        boundary = any(e["place"] == var and e["line"] == row for e in eff)
        if mine and boundary: return "note on boundary", mine[0]["ing"]
        return "note without boundary", (mine[0]["ing"] if mine else "")
    wanted = set().union(*(KINDS.get(e, set()) for e in evs - STRUCTURAL - NOTES)) if evs - STRUCTURAL - NOTES else set()
    if not wanted:
        return "no fact effect", "unmapped event " + "+".join(sorted(evs))
    effs = [e for e in eff if e["place"] == var and e["kind"] in wanted]
    here = [e for e in effs if e["line"] == row]
    # A field column with no effect of its own: its parent's effect (the
    # struct's scope end, its move) covers it; the model draws the field
    # from the parent's cell (fw69 M5).
    if not here and "." in (var or ""):
        parents = {var.rsplit(".", i)[0] for i in range(1, var.count(".") + 1)}
        if any(e["place"] in parents and e["kind"] in wanted and e["line"] == row for e in eff):
            return "parent fact + template", ""
    anns = [a for a in ann if a["place"] == var and a["kind"] in wanted and a["line"] == row]
    if not effs:
        return "no fact effect", (anns[0]["ing"] if anns else "")
    if not here:
        return "effect elsewhere", (anns[0]["ing"] if anns else "")
    if not anns:
        return "fact + template", ""
    # annotations.rs `lookup_enclosing`: each effect looks for an annotation
    # of its place and kind from its own HIR id outward to its statement.
    by_hir = collections.defaultdict(list)
    for a in [a for a in ann if a["place"] == var and a["kind"] in wanted]:
        by_hir[a["hir"]].append(a)
    resolved = {}
    for e in here:
        hit = next((h for h in e["ancestors"] if any(a["kind"] == e["kind"] for a in by_hir.get(h, []))), None)
        if hit: resolved.setdefault((hit, e["kind"]), set()).add(e["hir"])
    keyed = [a for (h, k) in resolved for a in by_hir[h] if a["kind"] == k]
    if not keyed:
        return "unkeyed annotation", anns[0]["ing"]
    if any(len(effects) > 1 for effects in resolved.values()):
        return "ambiguous key", keyed[0]["ing"]
    return "fact + annotation", keyed[0]["ing"]

def main():
    survey, out = sys.argv[1], sys.argv[2]
    ann, eff, nohir = load_census(os.path.join(survey, "census.tsv"))
    rows, by_cat, by_kind, examples = [], collections.Counter(), collections.defaultdict(collections.Counter), collections.defaultdict(list)
    svgs = sorted(os.listdir(os.path.join(survey, "svg")))
    untagged = 0
    for name in svgs:
        fx = name[:-4].replace("__", "/")
        text = open(os.path.join(survey, "svg", name)).read()
        for kind, var, row, events, clause in clauses(text):
            cat, ing = classify(kind, var, row, events, ann.get(fx, []), eff.get(fx, []))
            untagged += cat == "unclassified element"
            ekind = (kind or "?") if kind not in ("dot", "arrow") else ("arrow " if kind == "arrow" else "") + "+".join(events)
            rows.append((fx, kind, "->".join(v or "" for v in var) if isinstance(var, tuple) else var, row, ekind, cat, ing, clause))
            by_cat[cat] += 1
            by_kind[cat][ekind] += 1
            if len(examples[(cat, ekind)]) < 3:
                examples[(cat, ekind)].append((fx, rows[-1][2], row, clause[:160], ing))
    with open(out + "-clauses.tsv", "w") as fh:
        print("fixture\telement\tcolumn\trow\tevent\tcategory\tannotation\tclause", file=fh)
        for r in rows: print(*[str(x).replace("\t", " ") for x in r], sep="\t", file=fh)
    total = sum(by_cat.values())
    lost = sum(by_cat[c] for c in LOST)
    with open(out + "-summary.md", "w") as fh:
        print(f"# Clause coverage: {len(svgs)} SVGs, {total} clauses\n", file=fh)
        print(f"**At risk or lost: {lost} ({100*lost/total:.1f}%).** Annotations with no expression (RV3_ANN_NOHIR): {sum(nohir.values())}. Tooltips on elements this report doesn't classify: {untagged}.\n", file=fh)
        print("| Category | Clauses | Share |\n|---|---:|---:|", file=fh)
        for cat, n in by_cat.most_common():
            print(f"| {cat}{' (lost/moved)' if cat in LOST else ''} | {n} | {100*n/total:.1f}% |", file=fh)
        for cat in LOST:
            if not by_cat[cat]: continue
            print(f"\n## {cat}: {by_cat[cat]}\n\n| Event | Clauses | Examples |\n|---|---:|---|", file=fh)
            for ek, n in by_kind[cat].most_common(15):
                ex = "<br>".join(f"`{fx}` {v}@L{r}: {c}" + (f" [{i}]" if i else "") for fx, v, r, c, i in examples[(cat, ek)])
                print(f"| {ek} | {n} | {ex.replace('|', '/')} |", file=fh)
    print(open(out + "-summary.md").read())

if __name__ == "__main__":
    main()
