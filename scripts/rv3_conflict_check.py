#!/usr/bin/env python3
"""Find ownership rails carrying loans across conflicting operations.

The candidates come from the borrower, transfer and use graph, independent
of the rail's words and brush. This graph deliberately overapproximates
storage through calls and aliases. Only an actual crossing of two edited
rustc use sites can establish a conflict. Keep unresolved sites separate.
Run after rv3_readback and rv3_cuts on the same panel and source directory.
"""
import argparse
from bisect import bisect_right
from collections import Counter, defaultdict, deque
from concurrent.futures import ProcessPoolExecutor
from dataclasses import replace
import gzip
import hashlib
import json
import multiprocessing
import os
from pathlib import Path
import re
import subprocess
import sys
import traceback

import rv3_cuts
import rv3_holder_paint
import rv3_readback as rb
from rv3_strokes import Cuts, actual_binding, anonymous

FAIL = {"E0499", "E0501", "E0502", "E0503", "E0505", "E0506", "E0524"}
SCALAR = re.compile(r"(?:\(\)|!|[iu](?:8|16|32|64|128|size)|f(?:16|32|64|128)|char|bool|str)")
PART = re.compile(r"/(?:side[12]|line|bevel[12])$")
KEYS = ("file", "body", "local", "binding", "column", "mark", "lane", "row")


def encoded(x):
    return json.dumps(x, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def point(q):
    return "bb%d[%d]" % tuple(q)


def root(ev):
    return ev.get("place", {}).get("local")


def configure(args):
    global cfg
    cfg = args
    base = Path("scripts")
    rb.args = argparse.Namespace(view=args.root, combos=args.combos, generated=args.root/"generated",
                                 examples=args.root/"examples", work=args.root/"inspect", tests=args.tests,
                                 strokes_only=False)
    rb.viewer = sha((args.viewer).read_bytes())
    rb.driver = hashlib.sha256((base/"rv3_attachment_hir.rs").read_bytes()).digest()
    rb.sysroot = args.sysroot


def carrier_graph(c):
    """Coarse local-to-local provenance. No final decision uses this alone.

    Also follow a call with a borrowed receiver, e.g. push(&mut v, &s).
    Baseline and far-side compilations settle field overlap, killing a
    stored loan, lifetimes on call results, and execution alternatives.
    """
    edges = defaultdict(set)
    borrowed = defaultdict(set)
    loans = []
    for k, (site, kind, p, dst) in sorted(c.f.loans.items()):
        if site not in c.site:
            continue
        owner, holder = int(p[0]), int(dst[0])
        loans.append((k, site, kind, owner, holder))
        if kind in ("unique", "exclusive", "reserved"):
            borrowed[holder].add(owner)
    for site, ops in c.ops.items():
        if site not in c.site:
            continue
        receivers = {root(e) for e in ops if e["k"] in ("Assignment", "CallResult")}
        args = {root(e) for e in ops if e["k"] in ("Move", "Copy")}
        for e in ops:
            if e["k"] in ("Borrow","Reservation") and e.get("store"):
                edges[root(e)].add(e["store"]["local"])
            if e["k"] == "CallResult":
                for a in args:
                    receivers.update(borrowed[a])
        for a in args:
            edges[a].update(t for t in receivers if t is not None and t != a)
    return loans, edges


def flow(c):
    """Return holder, conflict row, loan and use. Include circular traces."""
    loans, edges = carrier_graph(c)
    uses = defaultdict(list)
    for site, ops in c.ops.items():
        if site not in c.site:
            continue
        for e in ops:
            k = e["k"]
            if k in ("Assignment", "CallResult", "Borrow", "Reservation", "Move", "Copy"):
                uses[root(e)].append((site, k, e))
    for index, start, kind, lender, store in loans:
        other = []
        for site, name, event in uses[lender]:
            if site == start:
                continue
            if kind == "shared":
                if name == "Copy" or (name == "Move" and event.get("copy_type")):
                    continue
                if name == "Borrow" and event.get("kind") == "Shared":
                    continue
            other.append((site, name))
        if not other:
            continue
        # Only consider conflicts with a route from the actual issue.
        todo = list(c.edges[start])
        reached = set()
        while todo:
            t = todo.pop()
            if t not in reached:
                reached.add(t)
                todo.extend(c.edges[t])
        other = [(s,n) for s,n in other if s in reached]
        if not other:
            continue
        trace = {store: (store,)}
        queue = deque([store])
        while queue:
            local = queue.popleft()
            if local and local != lender:
                for site, name in other:
                    row = c.site[site][2]
                    yield local, row, (index, point(start), kind, lender, trace[local], point(site), name)
            for out in sorted(edges[local]):
                if out not in trace:
                    trace[out] = trace[local] + (out,)
                    queue.append(out)


def candidates(d, work, stats):
    """Every named holder, including rails with no tooltip or pointer hit."""
    exported = rv3_cuts.load(work, d.source, d.bodies)
    d.anonymous = anonymous(d, exported)
    groups = defaultdict(list)
    for owner, facts in exported.items():
        d.legs.update({(owner, tag): leg for tag, leg in facts.legs.items()})
    for m, n in d.strokes:
        stats["strokes"] += 1
        if PART.search(m.id):
            stats["decorative"] += 1
            continue
        if m.end <= m.line:
            stats["same row"] += 1
            continue
        b = actual_binding(d, m, exported)
        if not b or b.body not in exported:
            stats["binding unresolved"] += 1
            continue
        name = rb.stripped(m.column)
        if m.column.startswith(("*", "(")) or name != b.name:
            stats["synthetic or dereference"] += 1
            continue
        field = "." in m.column
        if field:
            stats["field"] += 1
        v = d.bodies[b.body]["vars"][b.local]
        if not field and v.get("ref"):
            stats["direct reference"] += 1
            continue
        if SCALAR.fullmatch(v["ty"]):
            stats["scalar"] += 1
            continue
        groups[b.body,b.local].append((replace(m,binding=b), n))
        stats["owner intervals"] += 1
    stats["owners"] += len(groups)
    for owner in sorted({b for b,_ in groups}):
        c = Cuts(d, owner, exported[owner])
        possible = defaultdict(set)
        if os.environ.get("RV88_DIAGNOSTICS"):
            loans, graph = carrier_graph(c)
            with (cfg.out/f"graph-{os.getpid()}.jsonl").open('a') as log:
                log.write(encoded([d.name,owner,loans,[[a,sorted(z)] for a,z in graph.items()]])+chr(10))
        for local, row, why in flow(c):
            if (owner, local) in groups:
                possible[local, row].add(why)
        for (local, row), evidence in sorted(possible.items()):
            stats["candidate rows"] += 1
            rail = groups[owner, local]
            crossings = [(m, n) for m,n in rail if m.line <= row < m.end]
            if not crossings:
                stats["no crossing"] += 1
            for m, node in crossings:
                stats["crossings"] += 1
                yield c, m, node, row, sorted(evidence)


def read_at(d, m, row, lane, cache):
    b = m.binding
    test = replace(m, line=row, end=row+1, lane=lane)
    place = rv3_holder_paint.source_place(m)
    if not place: return "unspellable"
    key = b, place, tuple(d.inserts(test))
    if key not in cache:
        cache[key] = d.probe(test, b, place, conflict=True)
    return cache[key]


def crossing(d, m, row, cache):
    # A condition at the start of a branch can have an outside cut
    # and an inside cut. Do not substitute another branch's endpoint.
    late = read_at(d, m, row, m.lane, cache)
    if late not in FAIL:
        return None, late
    before = read_at(d, m, row-1, m.lane, cache)
    if m.lane and before == "no-gap":
        before = read_at(d, m, row-1, "", cache)
    return before, late


def repeat_read(d, m, row, lane, expected, cause):
    """Rebuild the actual edit. Require a diagnostic at the added use and
    another span in this row of the original source. Resolve the exact
    name before borrow checking even on an edit the compiler rejects.
    """
    b = m.binding
    place = rv3_holder_paint.source_place(m)
    if not place:
        return None
    expr = ("let _ = &(" + place + ");").encode()
    test = replace(m, line=row, end=row+1, lane=lane)

    def run(data, name):
        out = cfg.out / f"query{os.getpid()}.rmeta"
        proc = subprocess.run([cfg.out/"resolve", "--sysroot", cfg.sysroot, "--edition", "2024",
                              "--crate-type", "lib", "--crate-name", "rv", "-Awarnings",
                              "-Dunreachable-code", "--error-format=json", "--emit=metadata",
                              "-o", out, "-"], input=data, capture_output=True, timeout=90)
        out.unlink(missing_ok=True)
        if proc.returncode not in (0, 1):
            raise RuntimeError(("binding check failed", proc.returncode, proc.stderr[-1000:]))
        found = []
        for line in proc.stdout.splitlines():
            if not line.startswith(b"use "):
                continue
            parts = line.split()
            if int(parts[1]) <= name < int(parts[2]):
                found.append([int(parts[3]),int(parts[4])])
        errors = [json.loads(l) for l in proc.stderr.splitlines() if l.startswith(b"{")]
        if os.environ.get('RV88_DIAGNOSTICS'):
            with (cfg.out/f"diag-{os.getpid()}.jsonl").open('a') as log:
                detail=[((e.get('code') or {}).get('code'),e['message'],
                         [[t.get(q) for q in ('file_name','byte_start','byte_end','line_start','line_end','label')] for t in e['spans']])
                        for e in errors if e.get("level")=="error" and e.get('spans')]
                log.write(encoded([d.name,m.id,row,x,z,name,expected,[b.start,b.stop],proc.returncode,found,detail])+chr(10))
        return proc.returncode, found, [e for e in errors if e.get("level")=="error" and e.get("spans")]

    def chain(span):
        yield span
        while span.get("expansion"):
            span = span["expansion"]["span"]
            yield span

    # Independent wrapper. A pattern binding produced by “match (tail)”
    # can attract the entire move diagnostic onto an artificial name.
    # Name the result with a let and keep the original tail bytes intact.
    temp = b"__rv3_saved_value"
    while temp in d.source:
        temp += b"_"
    # Parentheses can shift rustc's move span outside the original
    # expression. Require the unmodified source span, even on a tail.
    opening = b"{ let " + temp + b" = "
    for x,z in d.inserts(test):
        prefix = b"\n" if x == z else opening + d.source[x:z] + b";\n"
        code = prefix + expr + (b"\n" if x == z else b"\n" + temp + b" }")
        name = x + len(prefix) + expr.rindex(place.encode())
        data = d.source[:x] + code + d.source[z:]
        # A binding declared inside a rewrapped tail isn't the earlier binding.
        if b.start >= x:
            continue
        result, resolved, errors = run(data, name)
        info = dict(insert=[x,z], lane=lane, queried=row, use=name, sha=sha(data))
        if result == 0 and expected == "ok" and resolved == [[b.start,b.stop]]:
            return {**info, "binding":resolved[0]}
        if not result or expected == "ok" or not errors or any((d.get("code") or {}).get("code") not in FAIL for d in errors):
            continue
        spans = []
        for diag in errors:
            if (diag.get("code") or {}).get("code") != expected:
                continue
            if not any(t["file_name"]=="<anon>" and t["byte_start"] <= name < t["byte_end"] for t in diag["spans"]):
                continue
            original = []
            for span in diag["spans"]:
                for t in chain(span):
                    if t["file_name"] != "<anon>":
                        continue
                    start, stop = t["byte_start"], t["byte_end"]
                    if x == z and start >= x + len(code):
                        start -= len(code)
                        stop -= len(code)
                    elif x < z and x+len(opening) <= start and stop <= z+len(opening):
                        start -= len(opening)
                        stop -= len(opening)
                    elif stop > x:
                        continue
                    if start < stop and bisect_right(d.offs,start) <= cause <= bisect_right(d.offs,stop-1):
                        original.append([start,stop,t["is_primary"]])
            if original:
                spans = sorted(original)
                break
        if not spans:
            continue
        if resolved==[[b.start,b.stop]]:
            return {**info,"binding":resolved[0],"original":spans}
    return None


def confirm(d,m,row,late,cache):
    k=(m.binding,m.column,m.lane,row,late)
    if k not in cache:
        lane=m.lane
        if lane and read_at(d,m,row-1,lane,cache)=="no-gap":
            lane=""
        before=repeat_read(d,m,row-1,lane,"ok",row)
        after=repeat_read(d,m,row,m.lane,late,row)
        cache[k]=dict(before=before,after=after) if before and after else {}
    return cache[k]



def physical_sides(d,m,node):
    """Match the transparent controller to all of the ink it covers.
    Preserve order and reject missing, extra, shifted and one-sided lines.
    """
    lanes=[(t,n) for t,n in d.strokes if t.id in
           (m.id+"/line",m.id+"/side1",m.id+"/side2")]
    inner=[n for n in node.iter() if n.tag.rsplit('}',1)[-1]=="line"]
    polys=[n for n in node.iter() if n.tag.rsplit('}',1)[-1]=="polygon"]
    if inner==[node] and not lanes and not polys:
        # A plain filled stroke is its own pointer target. Require the
        # same axis as the source binding, not a coincident neighbour.
        if not m.handle or node.get('data-hash')!=m.handle:
            return []
        if set(node.get('class','').split()) & {'solid','hollow','lent'} != {'solid'}:
            return []
        x,y,u,v=(float(node.get(a,'nan')) for a in ('x1','y1','x2','y2'))
        if not y<v or x!=u or (not m.lane and d.axes.get(m.handle)!=x):
            return []
        return [node]
    if len(polys)!=1 or bool(lanes)==bool(inner):
        return []
    if lanes:
        keys=("data-rv-line","data-rv-line-end","data-rv-mark","data-rv-kind",
              "data-rv-var","data-rv-state","data-rv-leg","data-hash")
        if any(t.lane!=m.lane or any(e.get(k)!=node.get(k) for k in keys) for t,e in lanes):
            return []
        inner=[e for t,e in sorted(lanes,key=lambda s:s[0].id)]
    corners=[tuple(map(float,p.split(","))) for p in polys[0].get("points","").split()]
    if len(corners)!=4 or not m.handle:
        return []
    a,b,c,e=corners
    if a==e or a==b or b==c or c==e:
        return []
    center=lambda a,b: tuple((x+y)/2 for x,y in zip(a,b))
    style="solid" if len(inner)==1 else "hollow"
    coords=[(center(a,e),center(b,c))] if style=="solid" else [(a,b),(e,c)]
    if len(coords)!=len(inner):
        return []
    for part, (p,q) in zip(inner,coords):
        if part.get("data-hash")!=m.handle or style not in part.get("class","").split():
            return []
        drawn=[tuple(float(part.get(k+n,"nan")) for k in ("x","y")) for n in ("1","2")]
        if any(not abs(x-y)<=1e-8 for i,j in zip(drawn,(p,q)) for x,y in zip(i,j)):
            return []
    return inner


def is_consistent(d,m,node,row):
    """Check the uninterrupted leading segment, the exact conflict row,
    and the complete dashed tail, even on a continuation without a caption.
    """
    sides=physical_sides(d,m,node)
    bound=d.baselines.get(row,0)-5
    if not sides or bound<0:
        return False
    for edge in ([node] if node not in sides else [])+sides:
        style={}
        for pair in edge.get("style","").split(";"):
            if not pair.strip():
                continue
            if ":" not in pair:
                return False
            k,v=map(str.strip,pair.split(":",1))
            if k in style:
                return False
            style[k]=v
        val=lambda k:style.get(k,edge.get(k))
        if (val("opacity") not in (None,"1","1.0") or val("display")=="none" or
            val("visibility") in ("hidden","collapse") or val("transform")):
            return False
        if edge is node and edge not in sides:
            continue
        if (val("stroke-opacity") not in (None,"1","1.0") or val("stroke") in ("none","transparent")
                or val("stroke-width") in ("0","0.0") or val("stroke-dashoffset")):
            return False
        pattern=val("stroke-dasharray")
        if not pattern or not re.fullmatch(r"\d+(?: \d+)+",pattern):
            return False
        intervals=list(map(int,pattern.split()))
        if len(intervals)%2:
            return False
        x,y,u,v=[float(edge.get(k)) for k in ("x1","y1","x2","y2")]
        if min(y,v)>=bound or m.line>=row:
            if intervals!=[4,4]:
                return False
        elif (x!=u or not y<bound<v or intervals[0]!=bound-y or
              set(intervals[1:])!={4} or sum(intervals)<v-y):
            return False
    return True



def evaluate(d, c, m, node, row):
    """Only here, after the compiler verdict, read the plotted answer."""
    reason = []
    if not is_consistent(d, m, node, row):
        reason.append("paint")
    claim = rv3_holder_paint.words(m)
    if not m.hit or len(m.words)!=2 or not all(m.words):
        reason.append("missing pointer")
    if not claim or claim[1] != row:
        reason.append("missing or wrong boundary")
    else:
        valid = rv3_holder_paint.witness(d, m, c, claim)
        if valid is not True:
            reason.append(["unproved explanation", valid])
    return reason


def inspect(d, work, scan=False):
    stats = Counter(files=1)
    cache = {}
    records = []
    for c, m, node, row, why in candidates(d, work, stats):
        b = m.binding
        info = dict(file=d.name, body=b.body, local=b.local, binding=[b.start,b.stop],
                    column=m.column, mark=m.id, lane=m.lane, row=row, evidence=why)
        if scan:
            info["family"] = "unprobed"
        else:
            before, late = crossing(d, m, row, cache)
            info.update(before=before, after=late)
            if late not in FAIL:
                info["family"] = "accepted" if late == "ok" else (
                    "unresolved" if late=="no-gap" else "other")
            elif before != "ok":
                info["family"] = "earlier" if before in FAIL else "unresolved"
            else:
                info["proof"] = confirm(d,m,row,late,cache)
                if info["proof"]:
                    info.update(reasons=evaluate(d, c, m, node, row),
                                styles=m.words, reached=bool(m.hit))
                    info["family"] = "conflict" if info["reasons"] else "verified"
                else:
                    info["family"] = "unresolved"
                    info["reason"] = "independent edit or binding was not confirmed"
        stats[info["family"]] += 1
        records.append(info)
    stats["distinct insertions"] += sum(len(k) == 3 for k in cache)
    stats["replayed crossings"] += sum(len(k) == 5 for k in cache)
    return stats, records



# Reverse the direction of the search. Account separately for every
# sentence printed in either style, even if the carrier graph missed it.
AFTER = re.compile(r"You can[’']t use (?:this value of )?\S+ after\b")
def captioned(d, work):
    stats = Counter(files=1)
    records = []
    cache = {}
    strokes = [(m,n) for m,n in d.strokes if any(AFTER.search(s) for s in m.words)]
    for m in d.marks:
        if m.role not in ("line","branch_line") and any(AFTER.search(s) for s in m.words):
            stats["other surface"] += 1
            stats["unresolved"] += 1
            records.append(dict(file=d.name,mark=m.id,styles=m.words,column=m.column,
                                family="unresolved",reason="not a rail",role=m.role))
    if not strokes:
        return stats,records
    stats["programs with rails"] += 1
    exported = rv3_cuts.load(work, d.source, d.bodies)
    d.anonymous = anonymous(d, exported)
    for owner, facts in exported.items():
        d.legs.update({(owner, tag): leg for tag, leg in facts.legs.items()})
    readers = {}
    primary = {m.id:(m,node) for m,node in d.strokes if not PART.search(m.id)}
    for m, node in strokes:
        stats["claims incl mirrors"] += 1
        base = PART.sub("",m.id)
        info = dict(file=d.name,mark=m.id,stem=base,column=m.column,lane=m.lane,
                    styles=m.words,reached=bool(m.hit),interval=[m.line,m.end])
        row = None
        records.append(info)
        def flag(family, reason=None):
            stats[family] += 1
            info["family"]=family
            if reason:info["reason"]=reason
        if base != m.id:
            stats["mirrors"] += 1
            if base not in primary:
                flag("unresolved","orphan")
                continue
            root,rootnode=primary[base]
            if (root.column,root.lane,root.words,root.handle)!=(m.column,m.lane,m.words,m.handle):
                flag("conflict","mirror identity or words")
                continue
            claim=rv3_holder_paint.words(root)
            if claim and is_consistent(d,root,rootnode,claim[1]):
                flag("matched mirror")
            else:
                flag("conflict","mirror geometry or wording")
            continue
        stats["primaries"] += 1
        b = actual_binding(d,m,exported)
        claim = rv3_holder_paint.words(m)
        if not b or b.body not in exported or not claim:
            flag("unresolved","binding" if not b or b.body not in exported else "wording")
            continue
        row = claim[1]
        m = replace(m,binding=b)
        info.update(body=b.body,binding=[b.start,b.stop],local=b.local,row=row,claim=claim)
        if b.body not in readers:
            readers[b.body]=Cuts(d,b.body,exported[b.body])
        c = readers[b.body]
        before, late = crossing(d,m,row,cache)
        info.update(before=before,after=late)
        # A separately drawn continuation has no new conflict.
        # Require the earlier boundary and verify its own paint too.
        lower = max(b.line, min(row-1,m.line))
        prior = [[r,read_at(d,m,r,m.lane,cache)] for r in range(lower,row)]
        info["prior"]=prior
        earlier = [r for r,v in prior if v in FAIL]
        if earlier:
            info["earlier"]=earlier
            flag("conflict","earlier rejected use")
            continue
        if late not in FAIL or before!="ok":
            flag("conflict" if late=="ok" else "unresolved","wrong or missing edit result")
            continue
        resolved = confirm(d,m,row,late,cache)
        info["proof"]=resolved
        if not resolved:
            flag("unresolved","repeat edit, span or binding")
            continue
        stats["repeated crossings"]+=1
        info["reasons"]=evaluate(d,c,m,node,row)
        flag("conflict" if info["reasons"] else "verified")
    stats["distinct insertions"] += sum(len(k) == 3 for k in cache)
    stats["replayed crossings"] += sum(len(k) == 5 for k in cache)
    return stats,records

def one(pair):
    file, digest = pair
    try:
        panels = cfg.root/"panels"
        d = rb.Drawing(panels, panels/(file+".z"))
        assert sha(d.source) == digest, file
        counts, entries = captioned(d,rb.args.work) if cfg.captions else inspect(d, rb.args.work, cfg.scan)
        return [file, digest, counts, entries, None]
    except Exception:
        return [file, digest, {}, [], traceback.format_exc()]


def main(args):
    args.sysroot = subprocess.check_output(["rustc","--print","sysroot"],text=True).strip()
    entries = [(k,s) for s,k in (line.split("\t") for line in
                                 (args.root/"sources.tsv").read_text().splitlines())]
    assert len(set(k for k,_ in entries)) == len(entries)
    if args.program:
        keys = set(args.program)
        entries = [(k,s) for k,s in entries if k in keys]
        assert len(keys) == len(entries)
    assert entries and 1 <= args.jobs <= 6
    if args.scan and (args.strict or args.captions):
        raise SystemExit("strict checking requires compiler edits")
    args.out.mkdir(parents=True,exist_ok=False)
    if not args.scan:
        lib=args.sysroot+"/lib"
        subprocess.run(["rustc","--edition","2024",Path(__file__).with_name("rv3_binding_check.rs"),
                        "-L",lib,"-C","link-args=-Wl,-rpath,"+lib,"-o",args.out/"resolve"],check=True)
    totals = Counter()
    ps = sorted(entries)
    with (args.out/"files.tsv").open("w") as f, (args.out/"proof.jsonl.gz").open("wb") as out, \
        gzip.GzipFile(filename="", fileobj=out, mode="wb",mtime=0) as proofs, \
        (args.out/"alerts.jsonl").open("w") as alerts, (args.out/"errors.jsonl").open("w") as errors, \
        ProcessPoolExecutor(max_workers=args.jobs, mp_context=multiprocessing.get_context("spawn"),
                            initializer=configure, initargs=(args,)) as pool:
        f.write("file\tsource\tcounts\n")
        for name,digest,counts,rows,error in pool.map(one, ps, chunksize=4):
            if error:
                errors.write(encoded(dict(file=name,error=error))+"\n")
                totals["errors"] += 1
                continue
            totals.update(counts)
            f.write(f"{name}\t{digest}\t{encoded(counts)}\n")
            for row in rows:
                line = encoded(row)+"\n"
                proofs.write(line.encode())
                if row["family"] in ("conflict","unresolved"):
                    alerts.write(line)
    if not args.scan:
        (args.out/"resolve").unlink()
    data = dict(manifest=sha((args.root/"sources.tsv").read_bytes()), requested=len(entries),
                driver=sha(Path(__file__).read_bytes()), totals=totals)
    (args.out/"counts.json").write_text(encoded(data)+"\n")
    print(encoded(data))
    if totals["errors"] or totals["files"] != len(entries):
        return 2
    return int(args.strict and (totals["conflict"]+totals["unresolved"])>0)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--root", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--program", action="append")
    ap.add_argument("--jobs", type=int, default=1)
    ap.add_argument("--scan", action="store_true")
    ap.add_argument("--captions", action="store_true", help="verify every printed holder conflict, independently of the carrier scan")
    ap.add_argument("--strict", action="store_true")
    ap.add_argument("--tests", type=Path, default=Path("rustviz-plugin/tests"))
    ap.add_argument("--combos", type=Path, default=Path(os.getenv("COMBOS", "combos")))
    ap.add_argument("--viewer", type=Path, default=Path("rustviz-lib/src/helpers.js"))
    raise SystemExit(main(ap.parse_args()))
