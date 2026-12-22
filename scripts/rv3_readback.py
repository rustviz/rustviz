"""Drawing-first audit. Read the viewer's joined strings and rustc directly.

No producer claims, mark classifications, obligation lists, proof tags,
or event identifiers are inputs. The SVG supplies geometry, the code
links and visible column/arm identities. Re-resolve those in rustc before
using them. The HIR and insertion driver are built by rv3_attachments.py.
Use rv3_hovers.mjs on the same render directories first.
"""
import argparse
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass
import difflib
import hashlib
import json
import multiprocessing
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import xml.etree.ElementTree as ET
import zlib

from rv3_words import clauses, interior_subject

def digest(data):
    return hashlib.sha256(data).hexdigest()


def loc(p):
    return "bb%d[%d]" % tuple(p)


def source_of(name):
    if name.startswith("combos/"):
        return args.combos / Path(name).name
    if name.startswith("generated/"):
        for folder in [args.generated, args.examples]:
            p = folder / Path(name).name
            if p.is_file():
                return p
        raise FileNotFoundError(name)
    return args.tests / name


def normalized(text):
    return "".join(text.split("// rustviz:")[0].split())


def stripped(name):
    return name.lstrip("*").split(".")[0].rstrip("₀₁₂₃₄₅₆₇₈₉")


@dataclass(frozen=True)
class Binding:
    body: int
    local: int
    name: str
    start: int
    stop: int
    line: int


@dataclass
class Mark:
    id: str
    column: str
    line: int
    end: int
    lane: str
    words: list
    hit: list
    binding: Binding | None
    role: str
    handle: str | None = None
    endpoints: tuple = ()
    symbols: tuple = ()


def rows(code, source):
    """Follow the code panel's printed tokens back to source byte positions.
    A row hidden by rustviz directives must not shift all following probes.
    """
    original = source.decode().splitlines(keepends=True)
    offs, pos = [], 0
    for line in original:
        offs.append(pos)
        pos += len(line.encode())
    panel = [e for e in code.iter() if e.get("data-rv-kind") == "code_line"]
    text = [re.sub(r"^\s*\d+\s*", "", "".join(e.itertext())) for e in panel]
    order = {}
    if len(text) == len(original):
        order = {i: i for i in range(len(text))}
    else:
        for i, j, n in difflib.SequenceMatcher(
            None, list(map(normalized, text)), list(map(normalized, original)), autojunk=False
        ).get_matching_blocks():
            order.update((i + k, j + k) for k in range(n))
    physical = {}
    tokens = defaultdict(set)
    for row, e in enumerate(panel):
        if row not in order:
            continue
        i = order[row]
        physical[int(e.get("data-rv-line"))] = i + 1
        # The line number's tail and the tails of unhighlighted spans
        # are part of the code too. A substring search for a highlighted
        # identifier can land inside a preceding, unhighlighted name.
        source_line = original[i]
        letters = [j for j, c in enumerate(source_line) if not c.isspace()]
        printed = []
        pieces = []
        def append(text):
            printed.extend(c for c in text or "" if not c.isspace())
        append(e.text)
        for t in e:
            if t.get("class") != "line-number":
                start = len(printed)
                word = "".join(t.itertext()).strip()
                append(word)
                # Function glyphs use hash. The neutral data-hash
                # on a function name is shared across the panel.
                h = t.get("hash") if t.get("class") == "fn" else t.get("data-hash")
                if h and word:
                    pieces.append((start, len(printed), h, word))
            append(t.tail)
        shown = "".join(printed)
        actual = "".join(source_line[k] for k in letters)
        if shown != actual:
            # The panel can suppress a rustviz directive at the very
            # end of the line, and the leading :: on a function path.
            # Require the entire remaining row including punctuation.
            code = re.sub(r"//\s*rustviz:\s*(?:skip|hide)\s*$", "", source_line)
            actual = "".join(code.split())
            if shown != actual:
                if not (pieces and pieces[0][0] == 0 and actual == "::" + shown
                        and any(t.get("class") == "fn" and t.get("hash") == pieces[0][2]
                                for t in e)):
                    continue
                letters = letters[2:]
        for start, stop, h, word in pieces:
            at = letters[start]
            if source_line[at:letters[stop - 1]+1] == word:
                a = offs[i] + len(source_line[:at].encode())
                tokens[h].add((a, a + len(word.encode())))
    return physical, tokens, offs


class Drawing:
    binding_type = Binding
    def __init__(self, root, path):
        self.name = str(path.relative_to(root))[:-2]
        self.source = source_of(self.name).read_bytes()
        raw = json.loads(zlib.decompress(path.read_bytes()))
        svg = raw["timeline_panel"]
        self.panel = ET.fromstring(svg)
        code = ET.fromstring(raw["code_panel"])
        self.physical, tokens, self.offs = rows(code, self.source)
        self.tokens = tokens
        self.baselines = {self.physical[int(e.get("data-rv-line"))]: int(e.get("y"))
                          for e in code.iter() if e.get("data-rv-kind")=="code_line" and
                          int(e.get("data-rv-line")) in self.physical}
        hits = args.view / ("hit-" + root.name) / path.relative_to(root)
        read = json.loads(zlib.decompress(hits.read_bytes()))
        if read["hash"] != digest(svg.encode()) or read["helperHash"] != viewer:
            raise ValueError(("stale hover capture", self.name))
        self.hir = defaultdict(list)
        text = args.work / "hirlog" / self.name
        if text.with_name(text.name + ".sha").read_text() != digest(self.source + driver):
            raise ValueError(("stale HIR", self.name))
        for entry in text.read_text().splitlines():
            kind, *vals = entry.split()
            self.hir[kind].append(tuple(int(v) if v.isascii() and v.isdecimal() else v for v in vals))
        self.bodies = {r["body"]: r for r in map(json.loads, zlib.decompress(
            path.with_suffix(".rustc").read_bytes()).splitlines())}
        self.bindings = defaultdict(list)
        self.by_definition = {}
        self.members = defaultdict(dict)
        self.static_decls = {}
        for body, r in self.bodies.items():
            decl = r.get("static_item")
            if (decl and not decl["nested"] and not r["hidden_owner"] and
                    not any(x["macros"] for x in (r["source"],decl["item"],decl["token"]))):
                a,z = decl["token"]["span"]
                first,last = decl["item"]["span"]
                if first <= a < z <= last and self.source[a:z].decode().removeprefix("r#") == decl["name"]:
                    binding = Binding(body, 0, decl["name"], a,z, r["source"]["line"])
                    self.static_decls[body] = binding
                    self.bindings[decl["name"]].append(binding)
                    self.by_definition[body,a,z] = binding
            for i, v in enumerate(r["vars"]):
                for n in v.get("names", []):
                    if n["place"]["projection"]:
                        continue
                    a, b = n["source"]["callsite"]
                    label = n["name"]
                    definitions=[(x,z) for x,z,_,_,owner,_,s in self.hir["definition"]
                                 if owner==body and str(s)==label and a<=x<z<=b]
                    if len(definitions)==1:
                        a,b=definitions[0]
                    binding = Binding(body, i, label, a, b, n["source"]["line"])
                    self.bindings[label].append(binding)
                    self.by_definition[body, a, b] = binding
        for a, b, _, _, body, indices, name in self.hir["member"]:
            key = self.by_definition.get((body, a, b))
            if key:
                self.members[key][tuple(map(int, str(indices).split(".")))] = str(name)
        self.decls = {}
        for binds in self.bindings.values():
            for key in binds:
                for lo, hi, first, last, a, b, *_ in self.hir["let"]:
                    if a <= key.start < key.stop <= b:
                        self.decls[key] = lo, hi, first, last
        self.legs = {(b, f"{id}.{i}"): (a, z, lo, hi, *extra)
                     for a, z, lo, hi, b, id, i, *extra in self.hir["leg"]}
        self.columns = {}
        self.axes = {}
        self.chosen = {}
        self.declared = defaultdict(list)
        self.equivalent = defaultdict(list)
        for binds in self.bindings.values():
            for key in binds:
                self.equivalent[key.body, key.start, key.stop].append(key)
        for e in self.panel.iter():
            if e.get("data-rv-kind") == "header":
                label = "".join(e.itertext()).split("|")[0].strip()
                h = e.get("data-hash")
                self.columns[h] = label
                if e.get("x"):
                    self.axes[h] = float(e.get("x"))
                name = stripped(label)
                candidates = self.bindings.get(name, [])
                defs = [b for b in candidates if (b.start,b.stop) in tokens[h]]
                if not defs and len(candidates)==1 and candidates[0].local:
                    defs = candidates
                if not defs and candidates and (hint:=re.fullmatch(
                        r"hdr:[^@.]+@b(\d+)_p\d+(?:\..*)?",e.get("data-rv-id",""))):
                    # Token links need not exist on a column repeated
                    # across bodies. Resolve the qualified header in
                    # the compiler's debug bindings. A unique owner must
                    # still agree with the row below.
                    defs=[b for b in candidates if b.local and b.body==int(hint[1])]
                # Or-pattern guard lowering can repeat one definition
                # in several MIR locals. A guard reference is a view
                # of the pattern binding, not a new source variable.
                for b in defs:
                    if self.bodies[b.body]["vars"][b.local].get("guard_ref") and any(
                        u!=b and (u.body,u.start,u.stop)==(b.body,b.start,b.stop)
                        for u in defs):
                        continue
                    if not any((u.body,u.start,u.stop)==(b.body,b.start,b.stop)
                               for u in self.declared[h]):
                        self.declared[h].append(b)
                if len(self.declared[h])==1:
                    self.chosen[h]=self.declared[h][0]
        # A projected header can be linked to the declaration of
        # the field, not the particular value of the enclosing struct.
        # Follow its exact parent column, then require the printed
        # root and resolved HIR binding to agree.
        headers = {j.get("data-rv-id"):j.get("data-hash") for j in self.panel.iter()
                   if j.get("data-rv-kind")=="header" and j.get("data-rv-id")}
        endpoints = defaultdict(set)
        for node in self.panel.iter():
            if node.get("data-rv-kind") == "header" and node.get("data-rv-var"):
                endpoints[node.get("data-rv-var")].add(node.get("data-hash"))
        links = {name:next(iter(keys)) for name, keys in endpoints.items() if len(keys)==1}
        self.symbol_handles = links
        from rv3_contact import loop_declarations
        self.loop_declarations=loop_declarations(self)
        # The for pattern may lack a code-panel link even though its
        # resolved use has one. An earlier linked declaration cannot
        # then identify the entire axis. Resolve individual occurrences.
        for (h, _), key in self.loop_declarations.items():
            if key not in self.declared[h] and self.declared[h]:
                self.declared[h].append(key)
                self.chosen.pop(h, None)
        from rv3_jump_ends import shared_ends
        shared_ends(self)
        for header,h in headers.items():
            root,sep,_=header.partition(".")
            if sep and h not in self.chosen and (binder:=self.chosen.get(headers.get(root))):
                if stripped(self.columns[h])==binder.name:
                    self.chosen[h]=binder
        self.stats = Counter(figures=1)
        self.issues = []
        self.unread = Counter()
        self.marks = []
        self.dot_candidates = {}
        elems = [e for e in self.panel.iter() if any(e.get(k) is not None for k in
                 ("data-rv-id", "data-tooltip-text", "data-tooltip-brief"))]
        self.strokes = []
        dots = {}
        observed = dict(read["list"])
        for i, e in enumerate(elems):
            obs = observed.get(i)
            if obs is None:
                # Uncaptioned strokes are still visible and carry a
                # privilege style. Keep these out of the text denominator.
                if e.get("data-rv-kind") not in ("line", "branch_line"):
                    continue
                obs = dict(id=e.get("data-rv-id"), words=["", ""])
            if obs["id"] != e.get("data-rv-id"):
                raise ValueError(("different shape", self.name, obs["id"]))
            keys={x.get("data-hash") for x in e.iter() if x.get("data-hash")}
            h = e.get("data-hash") or (next(iter(keys)) if len(keys)==1 else None)
            line = int(e.get("data-rv-line", 0))
            end = int(e.get("data-rv-line-end", line))
            column = self.columns.get(h, "")
            root_name = column.split(".")[0]
            key = self.chosen.get(h)
            if not key and line:
                # A column shared between match arms can carry
                # different definitions. Match this mark to the exact
                # HIR declaration token linked to the column.
                here=[b for b in self.declared[h] if b.line==self.physical.get(line,line)]
                if len(here)==1:
                    key,=here
            if not key and root_name and "." in column:
                parents = {self.chosen[x] for x, label in self.columns.items()
                           if label == root_name and x in self.chosen}
                if len(parents) == 1:
                    key, = parents
            lane = e.get("data-rv-leg", "")
            if not lane and (m := re.search(r"(?:^|;)g=([^;]+)", e.get("data-rv-mark", ""))):
                lane = m[1]
            if not key and self.declared[h] and line:
                row=self.physical.get(line,line)
                bodies=[(z-a,owner) for a,z,l,u,owner in self.hir["body"] if l<=row<=u]
                options=[]
                for candidate in self.declared[h]:
                    if candidate.line>row:
                        continue
                    local=[leg for (owner,_),leg in self.legs.items()
                           if owner==candidate.body and leg[8]<=candidate.start<candidate.stop<=leg[9]]
                    if local and not any(leg[10]<=row<=leg[3] and
                                         leg[-1] not in ("else","skip") for leg in local):
                        continue
                    if bodies and candidate.body!=min(bodies)[1]:
                        continue
                    options.append(candidate)
                if len(options)==1:
                    # Containment in an arm is a candidate for the
                    # surface checks. It cannot prove a direct use or
                    # a StorageDead on an axis with reused names.
                    if e.get("data-rv-kind") == "dot" and line == end:
                        self.dot_candidates[e.get("data-rv-id")], = options
                    else:
                        key,=options
            if (e.get("data-rv-kind")=="dot" and line==end
                    and links.get(e.get("data-rv-var"))==h):
                key=self.loop_declarations.get((h,self.physical.get(line,line)),key)
            mark = Mark(obs["id"], column, self.physical.get(line, line), self.physical.get(end, end),
                        lane, obs["words"], obs.get("hit"), key, e.get("data-rv-kind", ""), h,
                        tuple(links.get(e.get(attr, "")) for attr in ("data-rv-var", "data-rv-to")),
                        (e.get("data-rv-var",""),e.get("data-rv-to","")))
            if mark.role in ("line", "branch_line"):
                self.strokes.append((mark, e))
            if mark.role == "dot" and h in self.axes:
                for c in e.iter():
                    if c.get("cx"):
                        dots[mark.id] = (h, mark.line, float(c.get("cx")), float(c.get("cy")))
            if i not in observed:
                continue
            self.marks.append(mark)
            self.stats["joined targets"] += 1
            self.stats["pointer targets"] += bool(obs.get("hit"))
            self.stats["bound targets"] += key is not None
        self.tips = self.branch_tips(dots)
        from rv3_bound_dots import apply
        apply(self)
        # Only apply() can put an occurrence in dot_definitions.
        # Keep the previous surface checks on the other candidates.
        for mark in self.marks:
            if mark.binding is None and mark.id in self.dot_candidates:
                mark.binding = self.dot_candidates[mark.id]
                self.stats["bound targets"] += 1

    def branch_tips(self, dots):
        """A dot at the foot of a vertical side stroke occupies that
        lane even if the label is missing. Exclude joins on the column
        axis, diagonal connectors and points with an outgoing stroke."""
        self.stroke_lanes = {}
        self.return_lanes = {}
        if not dots:
            return {}
        ends = defaultdict(set)
        returns = defaultdict(set)
        touching = defaultdict(set)
        starts = set()
        for mark, e in self.strokes:
            if e.get("points"):
                points = [tuple(map(float, p.split(","))) for p in e.get("points").split()]
                if len(points) != 4:
                    continue
                # Measure the centerline between the two long sides.
                a, b, c, d = points
                x, y = ((a[i] + d[i])/2 for i in (0,1))
                u, v = ((b[i] + c[i])/2 for i in (0,1))
            elif e.get("x2"):
                x, y, u, v = (float(e.get(k)) for k in ("x1","y1","x2","y2"))
            else:
                continue
            starts.add((mark.handle, x, y))
            if mark.role == "branch_line" and mark.lane:
                touching[mark.handle, x, y].add(mark.lane)
                touching[mark.handle, u, v].add(mark.lane)
                # A connector returning from one branch can be the
                # only stroke at the join if all other branches exit.
                if x != u and y < v and u == self.axes.get(mark.handle):
                    returns[mark.handle, mark.end, u, v].add(mark.lane)
            if mark.role == "branch_line" and mark.lane and x == u and y < v:
                ends[mark.handle, mark.end, u, v].add(mark.lane)
        for i, (handle, row, x, y) in dots.items():
            lanes = touching.get((handle, x, y))
            if lanes and len(lanes) == 1:
                self.stroke_lanes[i] = next(iter(lanes))
                if lanes == returns.get((handle, row, x, y)):
                    self.return_lanes[i] = next(iter(lanes))
        return {i: next(iter(ends[p])) for i, p in dots.items()
                if p[2] != self.axes[p[0]] and len(ends[p]) == 1 and (p[0],p[2],p[3]) not in starts}

    def on_branch(self, m):
        return m.id not in self.tips or self.tips[m.id] == m.lane

    def leg(self, m):
        if m.lane and m.binding:
            for s in reversed(m.lane.split("/")):
                if (scope := self.legs.get((m.binding.body, s))) is not None:
                    return scope

    def flag(self, m, issue, why, style=None):
        self.issues.append(dict(file=self.name, mark=m.id, line=m.line, lane=m.lane, column=m.column,
                                declaration=m.binding and (m.binding.body, m.binding.local, m.binding.start),
                                issue=issue, why=why, words=m.words, style=style, reached=bool(m.hit)))
        self.stats["!" + issue] += 1

    def site(self, b, event):
        return self.bodies[b.body]["sites"][loc(event["at"])]

    def events(self, b, kinds):
        return (e for e in self.bodies[b.body]["events"] if e["k"] in kinds
                and e.get("place", {}).get("local") == b.local)

    def inserts(self, m):
        """The lane's exit is still inside the arm, even if the polyline
        runs alongside later arms. Preserve a tail's evaluation and result.
        """
        leg = self.leg(m)
        line = m.line
        if leg:
            a, b, lo, hi = leg[:4]
            if line >= hi:
                if self.source[b - 1:b] == b"}" and (a, b, lo, hi) in self.hir["block"]:
                    for start, end, *_ in self.hir["tail"]:
                        if a < start < end <= b - 1 and not self.source[end:b - 1].strip():
                            yield start, end
                            return
                    yield b - 1, b - 1
                else:
                    yield a, b
                return
            if line < lo:
                if self.source[a:a + 1] == b"{":
                    yield a + 1, a + 1
                return
        else:
            a, b = 0, len(self.source)
        if 0 < line < len(self.offs) and a < self.offs[line] <= b:
            yield self.offs[line], self.offs[line]
        for z in sorted({z for x, z, _, h in self.hir["stmt"]
                         if h == line and a <= x <= z <= b}, reverse=True):
            yield z, z
        for x, z, l, h in self.hir["tail"]:
            if a <= x < z <= b and h == line:
                yield x, z

    def probe(self, m, b, place, op="read", *, conflict=False, print_lenders=()):
        # b resolves the actual source name irrespective of diagram subscripts.
        if not re.fullmatch(r"[*]*(?:r#)?\w+(?:\.\w+)*", place):
            return "unspellable"
        expr = {"read": "let _ = &("+place+");", "mut": "let _ = &mut ("+place+");",
                "move": "let _rv3_move = "+place+";"}[op].encode()
        for x, z in self.inserts(m):
            prefix = b"\n" if x == z else b"match (" + self.source[x:z] + b") { _rv3_result => {\n"
            code = prefix + expr + (b"\n" if x == z else b"\n_rv3_result} }")
            data = self.source[:x] + code + self.source[z:]
            name = x + len(prefix) + expr.rindex(place.encode()) + place.index(b.name)
            key = digest(data + driver + str((b.start,name)).encode())
            if print_lenders:
                key = digest((key + repr(("print loans", m.line, print_lenders))).encode())
            cached = args.work / "edits" / key
            if not cached.exists():
                # A successful edit which actually used an older, same-
                # spelled binding is not evidence. Get Res::Local from
                # rustc for the occurrence introduced by this edit.
                out = args.work / f"probe{os.getpid()}.rmeta"
                result = sp.run([args.work/"hir", "--sysroot", sysroot, "--edition", "2024",
                                 "--crate-type", "lib", "--crate-name", "rv", "-Awarnings",
                                 "-Dunreachable-code", "--error-format=json", "--emit=metadata",
                                 "-o", out, "-"], input=data, capture_output=True)
                diag = [json.loads(l) for l in result.stderr.splitlines() if l.startswith(b"{")]
                status = "unknown"
                if not result.returncode:
                    status = "wrong-definition"
                    for use in result.stdout.splitlines():
                        if use.startswith(b"use "):
                            fields = use.split()
                            if int(fields[1]) <= name < int(fields[2]) and int(fields[6]) == b.start:
                                status = "ok"
                                break
                else:
                    errors = {(d.get("code") or {}).get("code", "syntax") for d in diag
                              if d.get("level") == "error" and d.get("spans")}
                    for d in diag:
                        if d["level"] == "error" and any(
                            t["byte_start"] <= name < t["byte_end"] for t in d["spans"]
                        ):
                            status = (d.get("code") or {}).get("code", "syntax")
                            if status == "E0382":
                                break
                    if status == "unknown":
                        status = ",".join(sorted(errors)) or "syntax"
                    if print_lenders:
                        # It isn't enough for the edited use to fail.
                        # Each claimed lender must have its own E0502,
                        # at this call, from its own mutable loan, with
                        # the newly inserted use in the same diagnostic.
                        seen = []
                        for err in diag:
                            spans = err.get("spans", [])
                            if (err.get("level") != "error" or (err.get("code") or {}).get("code") != "E0502"
                                    or not any(t["byte_start"] <= name < t["byte_end"] for t in spans)):
                                continue
                            for t in spans:
                                if not t["is_primary"] or t["line_start"] != m.line:
                                    continue
                                lender = data[t["byte_start"]:t["byte_end"]]
                                if any(not s["is_primary"] and s["line_start"] < m.line
                                       and data[s["byte_start"]:s["byte_end"]] == b"&mut " + lender
                                       for s in spans):
                                    seen.append(lender.decode())
                        if errors != {"E0502"} or sorted(seen) != sorted(print_lenders):
                            status = "different print loans"
                tmp = cached.with_suffix("."+str(os.getpid()))
                tmp.write_text(status)
                tmp.replace(cached)
            status = cached.read_text()
            if (status in ("ok", "E0381", "E0382", "E0425", "E0502", "E0596", "E0505", "E0506", "E0507")
                    or conflict and status in ("E0499", "E0501", "E0503", "E0524")):
                self.stats["edits "+op] += 1
                self.stats["arm edits"] += bool(self.leg(m))
                return status
        self.stats["no resolved edit"] += 1
        return "no-gap"

    def break_read(self, m, b):
        """A probe after a break on one arm can test only the surviving
        arm. Distinguish a join in the argument from the outer block
        result. Demand E0382 at the stated point in the original scope.
        """
        from rv3_outcome_claims import edited_read
        y = b.name
        if (m.column != y or m.lane or not b.local
                or self.source[b.start:b.stop] != y.encode()
                or not any((a, z, body, name)==(b.start, b.stop, b.body, y)
                           for a,z,_,_,body,_,name in self.hir["definition"])):
            return
        body = self.bodies[b.body]
        if not body["vars"][b.local]["arg"]:
            return
        # The same assignment to the result slot must be completed by
        # both arms. Derive both merge states by forward propagation.
        states = self.move_data(b, [])
        def incoming(span):
            ends = []
            dest = set()
            for bk in body["blocks"]:
                if not bk["real"] or bk["cleanup"]:
                    continue
                q = tuple(bk["end"])
                site = body["sites"][loc(q)]
                if tuple(site["span"]) != span:
                    continue
                if (site["macros"] or site["lowering"] or site["span"] != site["callsite"]
                        or len(bk["targets"]) != 1 or bk["targets"][0][1] != 0):
                    return
                ends.append(q)
                dest.add(tuple(bk["targets"][0]))
            if len(ends)!=2 or len(dest)!=1:
                return
            target,=dest
            entered={tuple(k["end"]) for k in body["blocks"] if k["real"] and not k["cleanup"]
                     and list(target) in k["targets"]}
            if set(ends)==entered:
                return target,ends
        choices = [(left,right,start,stop) for left,right,_,last,*_ in self.hir["break"] if last==m.line
                   for start,stop,_,row in self.hir["if"] if left<start<stop<=right and row==m.line]
        if len(choices)!=1:
            return
        left,right,start,stop=choices[0]
        moves = [e for e in self.events(b, ("Move",)) if not e["place"]["projection"]
                 and not e.get("copy_type") and e.get("move_out")
                 and start<=self.site(b,e)["span"][0]<self.site(b,e)["span"][1]<=stop]
        if len(moves)!=1:
            return
        issue = tuple(moves[0]["at"])
        lo,hi = self.site(b,moves[0])["span"]
        if not any(start<=x<=lo<hi<=z<=stop and (owner,u,v)==(b.body,b.start,b.stop)
                   for x,z,_,_,owner,u,v,*_ in self.hir["use"]):
            return
        inner = incoming((start,stop))
        if not inner:
            return
        point, ends=inner
        if (states[point]!={issue,None} or {frozenset(states[q]) for q in ends}
                !={frozenset({issue}),frozenset({None})}):
            return
        compiler = ["rustc","--edition","2024","--crate-name","rv","--crate-type","lib",
                    "-Awarnings","--emit=metadata","--error-format=json","-o",
                    str(args.work/f"resolution{os.getpid()}.rmeta"),"-"]
        probe = edited_read(args.work,sysroot,compiler,driver,self.source)
        if probe(start,stop,y,b.start)!="E0382":
            return
        if m.role=="dot":
            clauses=[f"At the join, {y} may have been moved out. Only some incoming paths leave it initialized, so you can’t read it.",
                     f"At the join, {y} isn’t initialized on every path because of a possible move."]
            if all(t.count(claim)==1 for t,claim in zip(m.words,clauses)):
                return dict(inside=[start,stop],move=issue,join=point,primary="E0382")
            return
        if m.role!="branch_line" or m.words!=[
                f"At the block’s exit, {y} may have been moved out, so you can’t read it.",
                f"At the block’s exit, {y} may have moved. No read there."]:
            return
        whole = [(a,z,end) for a,z,line,last,owner,_,_,end,*_ in self.hir["initializer"]
                 if line<m.line<m.end==last and a<left<right<z<=end and owner==b.body
                 and (a,z,line,last) in self.hir["block"]]
        if len(whole)!=1:
            return
        a,z,end=whole[0]
        merge=incoming((a,z))
        if not merge:
            return
        final, legs=merge
        if (states[final]!={issue,None} or {frozenset(states[q]) for q in legs}
                !={frozenset({issue,None}),frozenset({None})}):
            return
        if probe(end,end,y,b.start)!="E0382":
            return
        return dict(inside=[start,stop],move=issue,join=point,after=end,outcome=final,primary="E0382")

    def check_move(self, m):
        b = m.binding
        if not b or not m.line:
            return
        col = re.escape(m.column)
        if m.role in ("branch_line", "line", "dot") and any(re.search(
            rf"(?:^|, ){col} (?:may have (?:been )?moved|was moved out)|"
            rf"(?:^|, ){col} (?:has|had) (?:been )?moved", t) for t in m.words
        ) and ("read" in m.words[0] or "No read" in m.words[1]):
            self.stats["whole use predictions"] += 1
            spelling = m.column.replace(m.column.split(".")[0], b.name, 1)
            result = self.probe(m, b, spelling)
            at_exit = any("At the block’s exit," in t for t in m.words)
            if result == "ok" or at_exit:
                moved = self.probe(m, b, spelling, "move")
                exact = self.break_read(m, b)
                from rv3_loop_exits import bypass_read
                from rv3_bypasses import residual_read
                if exact:
                    self.stats["resolved block exits" if at_exit else "resolved break arguments"] += 1
                elif result=="ok" and not at_exit and bypass_read(self,m,b,args.work,sysroot,driver):
                    self.stats["resolved bypass reads"] += 1
                elif result=="ok" and not at_exit and residual_read(self,m,b,args.work,sysroot,driver):
                    self.stats["resolved residual reads"] += 1
                elif result == "ok":
                    self.flag(m, "N1", ["read accepted", spelling, "move", moved, self.leg(m)])
                else:
                    self.flag(m, "N1", ["unproved block exit", spelling, result])

    def forecast_str(self, m, b):
        # A caption in an unfinished let can describe the type once
        # bound. Check the exact Rust binding, both words and the
        # assignment in the arm under the line, even for a side with
        # no reachable pointer. The type is from the separate MIR dump.
        if b not in self.decls or not m.line or b.name!=m.column or m.role not in ("line","branch_line"):
            return False
        a,z,first,last=self.decls[b]
        v=self.bodies[b.body]["vars"][b.local]
        pattern=v.get("pattern") or {}
        if (not first<=m.line<last or not m.line<=m.end<=last or not v.get("user")
                or not v.get("immutable_ref") or v.get("ty")!="&str"
                or pattern.get("span")!=[b.start,b.stop]
                or not a<=b.start<b.stop<=z):
            return False
        label=m.column
        if (any(label+"(L" in s for s in m.words) or any(
                n.role=="header" and n.handle==m.handle and any(label+"(L" in s for s in n.words)
                for n in self.marks)):
            # Repeated names in a match. Confirm the receiving let
            # separately from the bindings used in its initializer.
            from rv3_contact import declaration_name
            from rv3_observe import Body
            if (self.chosen.get(m.handle)!=b or (b.start,b.stop) not in self.tokens[m.handle]
                    or m.endpoints!=(m.handle,None) or m.symbols[1]
                    or self.symbol_handles.get(m.symbols[0])!=m.handle
                    or not m.id.startswith(m.symbols[0]+"@L")):
                return False
            label=declaration_name(Body(self,self.bodies[b.body],[]),b,m.handle,m.column)
            if not label or label==m.column:
                return False
        if m.words!=[f"Once bound, {label} holds &str."]*2:
            return False
        leg=self.leg(m)
        if m.lane and not leg:
            return False
        for op in self.events(b, ("Assignment","CallResult")):
            x,y=self.site(b,op)["callsite"]
            if (not op["place"]["projection"] and a<=x<y<=z
                    and (not leg or leg[0]<=x<y<=leg[1])):
                return True
        return False

    def check_store(self, m):
        b = m.binding
        if any("Once bound, " in s and " holds " in s for s in m.words):
            if self.forecast_str(m,b):
                self.stats["after let &str"]+=1
            else:
                self.flag(m,"N6",["unproved &str forecast",m.words])
            return
        if b not in self.decls or not m.line:
            return
        a, z, first, last = self.decls[b]
        if first <= m.line < last and m.role in ("dot", "line", "branch_line"):
            self.stats["inside initializer"] += 1
            label = re.escape(m.column)
            root = m.column.split(".")[0]
            for style, text in enumerate(m.words):
                for sentence in clauses(text):
                    pred=re.search(rf"(?:^|[.,] ){label} (?:now )?(?:holds|owns|gets|receives|is initialized)\b", sentence)
                    if not pred:
                        continue
                    # A forecast must give the actual end of this HIR
                    # let, with no present-tense "now". Field captions
                    # can also give the construction that performs it.
                    when=re.search(r"\b(?:once the let ends on |at binding \()L(\d+)\)?\.$",sentence)
                    if when and self.physical.get(int(when[1]),int(when[1]))==last and " now " not in sentence:
                        self.stats["after let"]+=1
                        continue
                    # A short result forecast is meaningful only alongside
                    # the explicit let boundary on the very same mark.
                    receipt = re.fullmatch(rf"{label} gets Some\(String\) on L(\d+)\.",sentence)
                    if style == 1 and receipt and m.role == "dot" and not m.lane:
                        end = int(receipt[1])
                        full = f"{m.column} owns Some(String) once the let ends on L{end}."
                        if (self.physical.get(end,end) == last and full in clauses(m.words[0]) and
                                any(not op["place"]["projection"] and
                                    a <= self.site(b,op)["callsite"][0] < self.site(b,op)["callsite"][1] <= z
                                    for op in self.events(b, ("Assignment",)))):
                            self.stats["short let forecast"] += 1
                            continue
                    if sentence.endswith(" at binding.") and " now " not in sentence and any(
                        a<=self.site(b,op)["callsite"][0]<self.site(b,op)["callsite"][1]<=z
                        and (not self.leg(m) or self.leg(m)[0] <= self.site(b,op)["callsite"][0] < self.leg(m)[1])
                        for op in self.events(b, ("Assignment","CallResult"))
                    ):
                        self.stats["at binding"]+=1
                        continue
                    if "." in m.column and sentence.endswith(
                        f"{m.column} gets its value when Rust finishes constructing {root}."
                    ) and m.column.partition(".")[2] in self.members[b].values() and any(
                        a<=self.site(b,op)["callsite"][0]<self.site(b,op)["callsite"][1]<=z and
                        not op["place"]["projection"] for op in self.events(b,("Assignment","CallResult"))
                    ):
                        self.stats["on construction"]+=1
                        continue
                    self.flag(m, "N6", [self.source[a:z].decode()[:120], first, last], style)

    def check_holder(self, m):
        # A reference stored behind an immutable reference does not
        # let its current carrier exercise the original mutable loan.
        for style, text in enumerate(m.words):
            for match in re.finditer(r"\b(?:mutably borrowed|borrowed mutably|mutable borrow of [\w.]+)"
                                     r" (?:through|via|by) (\w+)", text):
                b = m.binding
                if not b:
                    continue
                name = stripped(match[1])
                found = [x for x in self.bindings[name] if x.body == b.body and x.line <= m.line]
                if len(found) != 1:
                    self.stats["unresolved holder"] += 1
                    continue
                h, = found
                ty = self.bodies[b.body]["vars"][h.local]
                self.stats["holder types"] += 1
                if ty.get("immutable_ref"):
                    place = "*" * max(1, ty["ty"].count("&")) + name
                    result = self.probe(m, h, place, "mut")
                    self.flag(m, "N7", [name, ty["ty"], place, result], style)

    def check_field_subject(self, m):
        if "." not in m.column or m.role != "dot":
            return
        root = m.column.split(".")[0]
        for style, text in enumerate(m.words):
            if not re.search(r"\b(?:drops|dropped|scope|moved out)\b", text):
                continue
            fields = re.findall(r"(?<!\w)" + re.escape(root) + r"(?:\.\w+)+", text)
            self.stats["field subjects"] += 1
            if fields and not any(x == m.column or x.startswith(m.column+".") for x in fields):
                self.flag(m, "N4", fields, style)

    def early_paths(self):
        """Follow every return-value assignment forward through rustc's
        executable edges. No use of producer path cues, proof IDs, or
        the line attached to StorageDead by the front end.
        """
        out = defaultdict(list)
        for body,r in self.bodies.items():
            written = {(a,z,lo,hi,k=="question") for k in ("leave","question")
                       for a,z,lo,hi,owner in self.hir[k] if owner==body}
            if not written:
                continue
            ends=defaultdict(list)
            returns={}
            for e in r["events"]:
                if e["k"]=="ScopeEnd":
                    ends[tuple(e["at"])].append(e["place"]["local"])
                if e["k"] in ("Assignment","CallResult") and e["place"]=={"local":0,"projection":[]}:
                    returns[tuple(e["at"])]=e
            for pt,e in returns.items():
                if not r["blocks"][pt[0]]["real"] or r["blocks"][pt[0]]["cleanup"]:
                    continue
                site=r["sites"][loc(pt)]
                x,y=site["callsite"]
                is_try=r["blocks"][pt[0]].get("lang")=="FromResidual" and e["k"]=="CallResult"
                spans=[span for span in written if span[0]<=x<=y<=span[1] and span[-1]==is_try]
                if not spans:
                    continue
                a,z,lo,hi,_=min(spans,key=lambda sp:sp[1]-sp[0])
                seen=set()
                work=[pt]
                while work:
                    p=work.pop()
                    if p in seen or (p!=pt and p in returns):
                        continue
                    seen.add(p)
                    for local in ends.get(p,[]):
                        out[body,local].append((hi if is_try else lo,pt,p,is_try,self.source[a:z].decode()[:80]))
                    i,j=p
                    block=r["blocks"][i]
                    for u,v in (block["targets"] if j==block["end"][1] else [(i,j+1)]):
                        if not r["blocks"][u]["cleanup"]:
                            work.append((u,v))
        return out

    def before_binding(self, b, pt):
        if b not in self.decls:
            return False
        a,z,*_=self.decls[b]
        r=self.bodies[b.body]
        x,y=r["sites"][loc(pt)]["callsite"]
        if not a<=x<y<=z:
            return False
        starts={tuple(op["at"]) for op in self.events(b, ("Assignment","CallResult"))}
        stops={tuple(op["at"]) for op in self.events(b, ("ScopeEnd",))}
        seen=set()
        work=list(starts)
        while work:
            q=work.pop()
            if q in seen or q in stops:
                continue
            seen.add(q)
            i,j=q
            block=r["blocks"][i]
            work.extend(tuple(v) for v in (block["targets"] if j==block["end"][1]
                else [(i,j+1)]) if not r["blocks"][v[0]]["cleanup"])
        return pt not in seen

    def exit_references(self, binding, origins, sentence):
        """Test a pattern-line reference against the edge entering this exit.

        A prefix can name both a pattern and the later return. Neither
        line may stand in for the other, even if their numbers coincide.
        """
        def numbers(text):
            return {self.physical.get(int(x),int(x)) for x in re.findall(r"\bL(\d+)\b",text)}

        condition, comma, effect = sentence.partition(", ")
        if not (comma and condition.startswith("When ") and " slice " in condition):
            return numbers(sentence), True
        from rv3_observe import Body
        from rv3_paths import fits, outcomes
        b = Body(self,self.bodies[binding.body],[])
        parts = condition[5:].split(" and ")
        tests = [p for p in parts if re.match(r"the L\d+ slice ",p)]
        refs = numbers(effect)
        other = numbers(" and ".join(p for p in parts if p not in tests))
        paths = [outcomes(b,pt[0]) for site,pt,*_ in origins if site in refs]
        self.stats["exit pattern checks"] += len(tests)
        verified = bool(paths) and all(any(fits(b,p,case) for case in cases)
                                      for p in tests for cases in paths)
        return refs | other, verified

    def check_receipt_type(self,m):
        """Does the result arrow deliver the referent or a reference?

        The header linked to the destination must name a particular
        rustc binding. Neither matching the caption to another same-named
        binding nor reading the producer's proof can settle this question.
        """
        if (m.role!="arrow" or not m.endpoints or not all(m.words)
                or not re.search(r"\b(?:receives|gets) (?:ownership of|the (?:im)?mutable reference moved from) ",m.words[0])):
            return
        h=m.endpoints[1]
        b=self.chosen.get(h)
        repeated = b is None
        if repeated and h and m.line == m.end:
            # A reused header must be linked to both declarations.
            # Only the exact MIR assignment to this HIR binding may
            # identify the destination of the arrow on its own row.
            from rv3_observe import shared_columns
            b=shared_columns(self).get((h,m.line))
            if (not b or b.line!=m.line or (b.start,b.stop) not in self.tokens[h]
                    or self.symbol_handles.get(m.symbols[1])!=h):
                return
        if not b or "." in self.columns.get(h,""):
            return
        body=self.bodies[b.body]
        var=body["vars"][b.local]
        if var.get("guard_ref") or not var.get("user"):
            return
        writes={tuple(e["at"]) for e in self.events(b,("Assignment",))
                if not e["place"]["projection"] and e["op"]=="Use"
                and (not repeated or body["sites"]["bb%d[%d]"%tuple(e["at"])]["span"]==[b.start,b.stop])
                and body["blocks"][e["at"][0]]["real"]
                and not body["blocks"][e["at"][0]]["cleanup"]}
        inputs=[(e["at"],e["place"]) for e in body["events"]
                if e["k"]=="Move" and e.get("move_out") and not e.get("copy_type")
                and tuple(e["at"]) in writes and e["place"]["projection"]]
        if not inputs:
            return
        mode="ownership of"
        if var["ref"]:
            mode="the "+("immutable" if var["immutable_ref"] else "mutable")+" reference moved from"
        evidence=dict(destination=b.name,local=b.local,body=b.body,declaration=[b.start,b.stop],
                      ty=var["ty"],ref=var["ref"],immutable=var["immutable_ref"],operands=inputs)
        self.stats["typed reference result" if var["ref"] else "typed owned result"]+=1
        qualified=f"{b.name}(L{b.line})"
        titles=[t for t in self.marks if t.role=="header" and t.handle==h]
        citations=any(f"{b.name}(L" in s for t in titles for s in t.words)
        if citations or any(f"{b.name}(L" in s for s in m.words):
            # Same spelling, two local definitions. Check the code link
            # and each displayed citation on this arrow independently.
            proof=(len(titles)==1 and titles[0].binding==b and b.line==m.line
                   and self.symbol_handles.get(m.symbols[1])==h
                   and (b.start,b.stop) in self.tokens[h]
                   and any((a,z,l,owner,name)==(b.start,b.stop,b.line,b.body,b.name)
                           for a,z,l,_,owner,_,name in self.hir["definition"])
                   and all(s.startswith(qualified+" ") for s in titles[0].words))
            evidence["qualified"]=qualified
            if not proof or not re.search(r"(?<![\w.])"+re.escape(qualified)+r" (?:receives|gets) "+mode+r" ",m.words[0]):
                self.flag(m,"result receipt type",evidence,0)
            if not proof or not m.words[1].endswith(" to "+qualified+"."):
                self.flag(m,"result receipt type",evidence,1)
        elif not re.search(r"(?<![\w.])"+re.escape(b.name)+r"(?:[₀-₉]*) (?:receives|gets) "+mode+r" ",m.words[0]):
            self.flag(m,"result receipt type",evidence,0)
        return evidence

    def check_parameters_and_loops(self):
        """Resolve two captions with no source variable at the owned value."""
        from rv3_observe import Body, only, pointer_targets
        from rv3_link_iterable_expressions import vector_inputs
        from rv3_link_numbered import column, pattern
        from rv3_borrows import edge_matches
        from rv3_paths import written_row

        params = {i for i, m in enumerate(self.marks)
                  if any(re.search(r"\bParameter \d+ owns its ", s) for s in m.words)}
        vectors = {i for i, m in enumerate(self.marks)
                   if any("vec! creates into the for loop" in s or "vec! result to the for loop" in s
                          for s in m.words)}
        if not params and not vectors:
            return
        targets = list(pointer_targets(self))
        matches = defaultdict(list)
        for raw in self.bodies.values():
            b = Body(self, raw, targets)
            if vectors:
                vector_inputs(b)
                for ids, hits, _ in b.conclusions:
                    for i, *spans in hits:
                        if i in vectors and all(len(seq) == 2 for seq in b.by_target[i].words):
                            matches[i].append((b.body, ids))
            if not params or raw["kind"] not in ("Fn", "AssocFn"):
                continue
            # A ref pattern borrows the String passed by value. The
            # binding is a reference. The numbered argument owns it.
            for i in b.kind["Parameter"]:
                slot = pattern(b, i)
                if not slot:
                    continue
                pos, row, _ = slot
                v = b.v[pos]
                if v["ty"] != "std::string::String" or v["ref"] or v["copy_type"] or not v["needs_drop"]:
                    continue
                ids = [n for n, e in enumerate(b.events) if e["place"]["local"] == pos
                       and not b.blocks[e["at"][0]]["cleanup"]]
                if any(b.events[n]["k"] in ("Move", "Assignment", "CallResult") for n in ids):
                    continue
                start = only(n for n in ids if b.events[n]["k"] == "Borrow"
                             and b.events[n]["place"] == b.events[i]["place"]
                             and b.site(n)["span"] == v["source"]["span"])
                drop = only(n for n in ids if b.events[n]["k"] == "DropSite")
                if start is None or drop is None:
                    continue
                loss = b.events[drop]
                if (loss["place"] != b.events[i]["place"] or loss["absent"] or not loss["arrivals"]
                        or any(not a["whole"] or a["absent"] or a["parts"] for a in loss["arrivals"])):
                    continue
                end = only(n for n in ids if b.events[n]["k"] == "LoanEnd" and edge_matches(b, start, n)
                           and b.events[n]["successor"] and not b.blocks[b.events[n]["successor"][0]]["cleanup"])
                if end is None:
                    continue
                handle = only({h for t in b.lines[row] if (h := column(b, t.m, pos))})
                for j in params:
                    m = self.marks[j]
                    if (handle and j in b.by_target and m.role == "line" and not m.lane
                            and m.handle == handle and m.endpoints == (handle, None)
                            and m.column == f"(parameter {pos})"
                            and (m.line, m.end) == (written_row(b, end), written_row(b, drop))
                            and m.words == [f"Parameter {pos} owns its String."] * 2):
                        matches[j].append((b.body, [i, start, end, drop]))
        for j in sorted(params | vectors):
            name = "numbered parameter ownership" if j in params else "vector loop acquisition"
            if only(matches[j]):
                self.stats["verified " + name] += 1
            else:
                self.flag(self.marks[j], name, "no unique typed origin, transfer or interval")

    def drop_subject(self, binding, column):
        var = self.bodies[binding.body]["vars"][binding.local]
        _, dot, member = column.partition(".")
        if not dot:
            return var
        # Resolve the actual projection through the binding's member
        # table and MIR operands. A suffix match on 'name' in 'e.name'
        # would silently check the wrong local.
        paths = {path for path, label in self.members[binding].items() if label == member}
        events = list(self.events(binding, ("Assignment", "CallResult", "Move", "Copy", "Operand")))
        for e in events:
            p = e["place"]["projection"]
            fields = e.get("fields") or []
            if (p and all(isinstance(q, dict) and "field" in q for q in p)
                    and len(fields) == len(p) and all(x is not None for x in fields)
                    and ".".join(fields) == member):
                paths.add(tuple(q["field"] for q in p))
        if len(paths) != 1:
            return None
        indices, = paths
        place = dict(local=binding.local, projection=[{"field": n} for n in indices])
        operands = {(e["type"], e["repr"]["glue"]) for e in events if e["place"] == place}
        if len(operands) != 1:
            return None
        (ty, needs), = operands
        if var.get("has_param"):
            matched = [q for q in var.get("generic_fields", ()) if q["place"] == place]
            if len(matched) != 1 or matched[0]["needs_drop"] != needs:
                return None
            return matched[0]
        if var.get("has_param") is None and var["needs_drop"]:
            return dict(ty=ty, needs_drop=needs)
        return dict(ty=ty, needs_drop=needs, has_param=False)

    def check_drop_nouns(self):
        # Resolve the column through HIR. The active variant alone
        # cannot say whether the binding's type needs drop. Equally,
        # generic drop glue may become a no-op after substitution.
        for m in self.marks:
            if not m.hit or m.role != "dot":
                continue
            for style, words in enumerate(m.words):
                if re.search(r"(?:Its (?:resource|value) is dropped|(?:Resource|Value) dropped)\. "
                             r"(?:\w+ has no fields to drop|No field of \w+ needs dropping)\.", words):
                    self.flag(m, "variant drop wording", "redundant drop before variant", style)
                for match in re.finditer(
                    r"(?<![\w.])(?:Its (value|resource) is dropped\.|(Value|Resource) dropped\."
                    r"|(\w+(?:\.\w+)*)’s (value|resource) is dropped when the function returns\.)",
                    words,
                ):
                    noun = (match[1] or match[2] or match[4]).lower()
                    binding = m.binding
                    if not binding or (match[3] and match[3] != m.column):
                        self.flag(m, "drop subject", match[0], style)
                        continue
                    var = self.drop_subject(binding, m.column)
                    if var is None:
                        self.flag(m, "drop projection", match[0], style)
                        continue
                    if var["needs_drop"] and "has_param" not in var:
                        # Legacy compiler dump. Do not infer type parameters
                        # from an identifier like T or from the caption.
                        self.stats["drop noun without type parameter data"] += 1
                        continue
                    resource = var["needs_drop"] and not var["has_param"]
                    if resource != (noun == "resource"):
                        self.flag(m, "drop noun", [match[0], var["ty"],
                                  var["needs_drop"], var.get("has_param")], style)
                    else:
                        self.stats["drop noun " + noun] += 1

    def check_exits(self):
        by_origin = self.early_paths()
        marks=defaultdict(list)
        for m in self.marks:
            if m.binding and m.line and m.role=="dot" and "." not in m.column:
                marks[m.binding].append(m)
        for b,group in marks.items():
            origins=by_origin.get((b.body,b.local))
            if not origins:
                continue
            need={site for site,_,_,_,_ in origins}
            # A question mark or explicit return in this binding's own
            # initializer can reach StorageDead without reaching the
            # binding. Confirm the write cannot precede this exit.
            for site,pt,_,_,_ in origins:
                if self.before_binding(b,pt):
                    self.stats["exit before binding"]+=1
                    need.discard(site)
            for style in (0,1):
                found=set()
                candidates=[]
                for m in group:
                    label=re.escape(m.column)
                    for s in clauses(m.words[style]):
                        if not re.search(rf"\b(?:{label} (?:goes out of scope|leaves scope)|(?:scope|Scope) for {label}|\bwithout initializing {label}|{label} (?:isn’t initialized on exit|never initialized))\b",s):
                            continue
                        self.stats["exit statements"]+=1
                        candidates.append(m)
                        if "skipped the binding" in s and any(a<b.start<z and b";" in self.source[a:z]
                                and b"=" not in self.source[a:z] for a,z,*_ in self.hir["let"]):
                            self.flag(m,"N5-binding",[s,origins],style)
                        # Test the lines after decoding source gap numbers.
                        # A Boolean call returning false need not exit
                        # the surrounding function. Its own line belongs
                        # to its predicate only after replaying that edge.
                        if " returns " in s and " on L" in s:
                            from rv3_short_circuit import call_heading
                            s = call_heading(self, m, b, s)
                        if re.search(r"\bL\d+\b",s) and re.search(r"\breturn(?:s|ing)?|early exit|\? fails",s):
                            # A declaration in the result is a different
                            # citation from the line of the early return.
                            if f"without initializing {m.column}(L" in s:
                                from rv3_contact import declaration_name
                                from rv3_observe import Body
                                name=declaration_name(Body(self,self.bodies[b.body],[]),b,m.handle,m.column)
                                if not name or name==m.column or not s.endswith(f" without initializing {name}."):
                                    self.flag(m,"N5-binding",[s,origins],style)
                                    continue
                                s=s.removesuffix(f" without initializing {name}.")+f" without initializing {m.column}."
                            cited,conditions = self.exit_references(b,origins,s)
                            if (not conditions or not cited or not cited<={site for site,*_ in origins}
                                    or "ends here" in s and m.line not in cited):
                                self.flag(m,"N5-line",[s,origins],style)
                            found.update(cited)
                        if m.line in need:
                            found.add(m.line)
                if not candidates:
                    # No exit statement about this name to evaluate.
                    # The separate operation inventory checks omissions.
                    self.stats["end outside exit text"]+=1
                    continue
                self.stats["exit groups"]+=1
                if need-found:
                    self.flag(candidates[-1],"N5",[sorted(need-found),origins],style)

    def move_data(self, b, projection):
        # Independent forward propagation of field status through rustc's
        # executable edges. Track the move location, preserving alternatives
        # at joins. All stores covering this part kill the previous move.
        k = (b, str(projection))
        if k in self.moves:
            return self.moves[k]
        r = self.bodies[b.body]
        effects = defaultdict(list)
        for e in self.events(b, ("Move", "Assignment", "CallResult", "ScopeEnd", "DropSite")):
            q = e["place"]["projection"]
            if q != projection[:len(q)]:
                continue
            if e["k"] == "Move" and (e.get("copy_type") or not e.get("move_out")):
                continue
            effects[tuple(e["at"])].append(e)
        seen = defaultdict(set)
        work = [((0, 0), None)]
        while work:
            p, state = work.pop()
            if state in seen[p]:
                continue
            seen[p].add(state)
            i, j = p
            block = r["blocks"][i]
            for u, v in (block["targets"] if j == block["end"][1] else [(i, j+1)]):
                if r["blocks"][u]["cleanup"]:
                    continue
                active = state
                for e in sorted(effects[p], key=lambda e: e["k"] != "Move"):
                    active = p if e["k"] == "Move" and e["place"]["projection"] == projection else None
                work.append(((u, v), active))
        self.moves[k] = seen
        return seen

    def check_parts(self, m):
        b = m.binding
        if not b or not m.line or not m.column:
            return
        text, brief = m.words
        if not re.search(r"(?:moved out|partial move|may have moved|No whole use|as a whole)", text+" "+brief):
            return
        if m.role not in ("branch_line", "line", "dot"):
            return
        stop = m.role == "dot"
        if stop and not re.search(r"Rust drops|out of scope|leaves scope", text+" "+brief):
            return
        root = m.column.split(".")[0]
        if not re.search(re.escape(m.column)+r"(?![\w])", text+" "+brief):
            return
        r = self.bodies[b.body]
        mvs = [e for e in self.events(b, ("Move",)) if e.get("move_out") and not e.get("copy_type")
               and e["place"]["projection"] and self.site(b,e)["line"] <= m.line]
        groups = defaultdict(list)
        for e in mvs:
            groups[e["at"][0]].append(e)
        for events in groups.values():
            by_parent = defaultdict(set)
            for e in events:
                path=e["place"]["projection"]
                if not all(isinstance(x,dict) and ("downcast" in x or "field" in x) for x in path):
                    continue
                last=path[-1].get("field")
                if last is not None:
                    by_parent[str(path[:-1])].add(last)
            for parent, indices in by_parent.items():
                if len(indices) < 2 or "downcast" not in parent:
                    continue
                for style, t in enumerate(m.words):
                    mentioned = {i for i, n in enumerate(("first", "second", "third", "fourth", "fifth"))
                                 if re.search(r"\b"+n+r"\b",t)}
                    if mentioned and indices - mentioned:
                        self.flag(m,"N2",[parent, sorted(indices), [e["at"] for e in events]],style)
        projection = self.members[b]
        if not projection:
            return
        # Normal entry sites *at* this visible gap, not the precomputed
        # start of a potentially much longer product interval.
        points = []
        arm = self.leg(m)
        for block in r["blocks"]:
            if block["cleanup"] or not block["real"]:
                continue
            i, count = block["end"]
            for j in range(count+1):
                site = r["sites"][loc((i,j))]
                if site["line"] != m.line:
                    continue
                a,z=site["callsite"]
                if arm and m.line > arm[2] and not (arm[0] <= a <= z <= arm[1]):
                    continue
                if stop:
                    if site.get("ends_slot")==b.local or any(e["at"]==[i,j] for e in self.events(b, ("DropSite",))):
                        points.append((i,j))
                    continue
                for u,v in (block["targets"] if j==count else [(i,j+1)]):
                    after = r["sites"][loc((u,v))]
                    if not r["blocks"][u]["cleanup"] and after["line"] > m.line:
                        if arm and m.line==arm[2] and not (arm[0]<=after["callsite"][0]<=arm[1]):
                            continue
                        points.append((u,v))
        # Adjacent match arms can end in the same merge block.
        # A non-forked column also crosses the incoming edge to the
        # next arm, before that arm's first instruction. Inspect it
        # even if its predecessor is above the start of the stroke.
        if not stop and not arm and m.line<m.end:
            for (owner,_),leg in self.legs.items():
                if (owner!=b.body or leg[-1]!="match" or
                        not leg[6]<=m.line<leg[10]<=m.end):
                    continue
                for block in r["blocks"]:
                    if block["cleanup"] or not block["real"]:
                        continue
                    last=r["sites"][loc(block["end"])]
                    if last["line"]>=m.line:
                        continue
                    for i,j in block["targets"]:
                        u,v=r["sites"][loc((i,j))]["callsite"]
                        if not r["blocks"][i]["cleanup"] and (
                                leg[0]<=u<v<=leg[1] or leg[8]<=u<v<=leg[9]):
                            points.append((i,j))
        if not points:
            return
        known = {}
        for e in mvs:
            path=e["place"]["projection"]
            if not all(isinstance(q,dict) and "field" in q for q in path):
                continue
            fields=tuple(q["field"] for q in path)
            if fields not in projection:
                continue
            name = root+"."+projection[fields]
            if not name.startswith(m.column+"."):
                continue
            states = self.move_data(b,path)
            # ScopeEnd can follow DropSite of the same local. Check
            # before the drop, where the field list was decided.
            values=[states[pt] for pt in points if states[pt]]
            if stop:
                values=[v for pt,v in zip(points,values) if v!={None} or not any(
                    e["at"]==list(pt) for e in self.events(b,("ScopeEnd",)))]
            if values and all(None not in v for v in values):
                known[name] = [x for s in values for x in s]
        if known:
            self.stats["certain partial"] += 1
            for style,t in enumerate(m.words):
                if re.search(r"Part of [\w.]+ may have|Possible partial move", t):
                    self.flag(m,"N3-certainty",[known,points],style)
                if (len(known)>1 and any(name in t for name in known)
                        and not re.search(r"\b(?:All|all|both|remaining|other) (?:its )?fields\b",t)):
                    missing=[name for name in known if name not in t]
                    if missing:
                        self.flag(m,"N2", [missing, known,points],style)
            if not stop:
                for fields, member in projection.items():
                    name=root+"."+member
                    if not name.startswith(m.column+".") or len(fields)<2:
                        continue
                    if any(other!=fields and other[:len(fields)]==fields for other in projection):
                        continue
                    if any(name==moved or name.startswith(moved+".") for moved in known):
                        continue
                    if all(any(re.search(r"(?<![\w.])"+re.escape(root+"."+projection[fields[:i]])+
                                            r"(?!\w|\.\w)",t) for i in range(1,len(fields)+1) if fields[:i] in projection)
                           for t in m.words):
                        continue
                    if self.probe(m,b,b.name+"."+member)=="ok":
                        self.flag(m,"N3-readable",[name,known,points])

    def separate_borrows(self,m,s):
        b=m.binding
        if not b:
            return []
        if "Rust borrows " in s and "immutably, then reborrows it for " in s:
            from rv3_lending import fresh_sites
            return fresh_sites(self,m,s)
        branch=self.leg(m)
        sites=[]
        head=s.rsplit(", ",1)[-1].split(" borrows ",1)[0]
        # An introductory condition lowercases "This", never a
        # callee name. Count sites only after reading that condition.
        if head == "this call":
            from rv3_observe import statement
            lead, body = statement(s)
            if not lead or not body.startswith("this call borrows "):
                return []
            head = "This call"
        r=self.bodies[b.body]
        for slot in self.equivalent[b.body,b.start,b.stop]:
            for e in self.events(slot,("Borrow","Reservation")):
                if self.site(b,e)["line"]!=m.line or not r["blocks"][e["at"][0]]["real"]:
                    continue
                lo,hi=self.site(b,e)["callsite"]
                if branch and not branch[0]<=lo<hi<=branch[1]:
                    continue
                if (" immutably" in s)!=(e["kind"]=="Shared"):
                    continue
                if head.endswith("!"):
                    if not self.source[lo:hi].decode().startswith(head):
                        continue
                else:
                    uses={tuple(op["at"]) for op in r["events"] if op["k"] in ("Copy","Move")
                          and op["place"]==e["store"] and op["op"]=="Call"}
                    if not any(tuple(op["at"]) in uses and op["k"]=="CallResult"
                            and (head=="This call" or (op.get("callee") or "").split("::")[-1]==head)
                            and self.site(b,op)["line"]==m.line for op in r["events"]):
                        continue
                sites.append(tuple(e["at"]))
        return set(sites)

    def check_dups(self, m):
        for style, text in enumerate(m.words):
            sentences = Counter(s.removesuffix(".") for s in clauses(text))
            for s,n in sentences.items():
                if " borrows " not in s:
                    continue
                for t in sentences:
                    if t.startswith(s+" "):
                        self.flag(m, "V1", [s,t],style)
                if n>1:
                    sites=self.separate_borrows(m,s)
                    if len(sites)!=n:
                        self.flag(m,"V1",[s,n,sorted(sites)],style)
                    else:
                        self.stats["repeated borrow operations"]+=n

    def check_call_spelling(self):
        """A path remains case sensitive even after an English condition."""
        names = {self.source[x[6]:x[7]].decode() for x in self.hir["application"]}
        for body in self.bodies.values():
            for block in body["blocks"]:
                if block.get("lang") and block.get("callee"):
                    names.add("::".join(block["callee"].split("::")[-2:]))
        wrong = {s[0].lower()+s[1:]:s for s in names
                 if s and s[0].isupper() and re.fullmatch(r"\w+(?:::\w+)+",s)}
        for s in names:
            wrong.pop(s, None)
        if not wrong:
            return
        for m in self.marks:
            for style, text in enumerate(m.words):
                if "::" not in text:
                    continue
                for s in re.findall(r"(?<![\w:])\w+(?:::\w+)+", text):
                    if s in wrong:
                        self.flag(m,"qualified call",[s,wrong[s]],style)
                    elif s in names:
                        self.stats["matching qualified calls"]+=1

    def audit(self):
        from rv3_language import parse
        self.moves = {}
        if args.strokes_only:
            from rv3_strokes import inspect
            inspect(self,args.work)
            return self.issues, self.stats, self.unread
        for m in self.marks:
            if m.id in self.tips:
                self.stats["side stroke endpoints"] += 1
                if not self.on_branch(m):
                    self.flag(m, "dot off its branch", self.tips[m.id])
        from rv3_loop_exits import inspect as inspect_loop_exits
        inspect_loop_exits(self, args.work, sysroot, driver)
        self.check_exits()
        self.check_parameters_and_loops()
        self.check_drop_nouns()
        from rv3_paths import inspect_epilogues
        inspect_epilogues(self)
        from rv3_outcome_claims import inspect_live
        inspect_live(self)
        from rv3_joint_receivers import inspect as inspect_joint_receivers
        inspect_joint_receivers(self)
        from rv3_borrow_intervals import inspect_live as inspect_borrow_intervals
        inspect_borrow_intervals(self)
        self.check_call_spelling()
        if self.static_decls:
            from rv3_statics import inspect
            inspect(self)
            from rv3_static_access import inspect
            inspect(self)
        from rv3_receivers import inspect
        inspect(self)
        from rv3_receiver_reads import inspect
        inspect(self)
        from rv3_interval_order import inspect
        inspect(self)
        from rv3_result_order import inspect
        inspect(self)
        from rv3_write_order import inspect
        inspect(self)
        from rv3_or_choices import inspect
        inspect(self)
        from rv3_receipt_order import inspect
        inspect(self)
        from rv3_operand_order import inspect
        inspect(self)
        from rv3_trait_objects import inspect
        inspect(self)
        from rv3_previous_loop import inspect
        inspect(self)
        from rv3_box_layout import inspect
        inspect(self)
        from rv3_branch_borrow import inspect
        inspect(self)
        from rv3_guard_positions import inspect
        inspect(self)
        from rv3_guard_transfers import inspect
        inspect(self)
        from rv3_decision_transfers import inspect
        inspect(self)
        from rv3_message_actions import inspect
        inspect(self)
        from rv3_comparison_releases import inspect
        inspect(self)
        from rv3_reassigned_loans import inspect
        inspect(self)
        from rv3_visible_receivers import inspect
        inspect(self)
        from rv3_field_receivers import inspect
        inspect(self)
        from rv3_literals import inspect
        inspect(self)
        from rv3_components import inspect
        inspect(self)
        from rv3_end_origins import inspect
        inspect(self)
        from rv3_pointers import inspect
        inspect(self)
        from rv3_patterns import inspect
        inspect(self)
        from rv3_additions import inspect
        inspect(self)
        from rv3_vectors import inspect
        inspect(self)
        from rv3_reborrows import inspect
        inspect(self)
        from rv3_bound_refs import inspect
        inspect(self)
        from rv3_transfers import inspect
        inspect(self)
        from rv3_routes import inspect
        inspect(self)
        from rv3_overwrites import inspect
        inspect(self)
        from rv3_scope_exits import inspect
        inspect(self)
        from rv3_before_lender import inspect
        inspect(self)
        from rv3_closure_moves import inspect
        inspect(self)
        from rv3_panic_paths import inspect
        inspect(self)
        from rv3_iteration_names import inspect
        inspect(self)
        from rv3_jump_ends import inspect
        inspect(self)
        from rv3_passes import inspect
        inspect(self)
        from rv3_positions import inspect
        inspect(self)
        from rv3_question_paths import inspect
        inspect(self)
        from rv3_short_circuit import inspect
        inspect(self)
        from rv3_guard_ends import inspect
        inspect(self)
        from rv3_lexical_ends import inspect
        inspect(self)
        from rv3_array_moves import inspect
        inspect(self)
        from rv3_lane_fields import inspect
        inspect(self)
        from rv3_condition_notes import inspect
        inspect(self)
        from rv3_break_receipts import inspect
        inspect(self)
        from rv3_contradictions import inspect
        inspect(self)
        from rv3_strokes import closure_caption, closure_window
        for m in self.marks:
            if (stop := closure_window(self,m)) or any(
                    "comes into scope after the let on" in w for w in m.words):
                if not closure_caption(self, m, stop):
                    self.flag(m,"closure binding scope",[stop,list(m.words)])
                else:
                    self.stats["closure binding intervals"]+=1
            self.check_move(m)
            self.check_store(m)
            self.check_holder(m)
            self.check_receipt_type(m)
            self.check_field_subject(m)
            self.check_parts(m)
            from rv3_component_histories import components
            components(self,m)
            self.check_dups(m)
            for style, text in enumerate(m.words):
                for s in clauses(text):
                    self.stats["sentences"]+=1
                    if bad:=interior_subject(s):
                        self.flag(m,"sentence case",[bad[0],s],style)
                    kind = parse(s,m,self)
                    if not kind:
                        self.stats["unread"]+=1
                        self.unread[(m.role,s)]+=1
                    else:
                        self.stats["read "+kind]+=1
        return self.issues, self.stats, self.unread


def process(job):
    drawing = Drawing(*job)
    group = drawing.name.split("/")[0]
    if group == "generated" and not Path(drawing.name).name.startswith("seed"):
        group = "focused"
    elif group not in ("generated", "book", "combos"):
        group = "corpus"
    return (group, *drawing.audit())


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path,nargs="+")
    p.add_argument("--tests", type=Path, default=Path("rustviz-plugin/tests"))
    p.add_argument("--viewer", type=Path, default=Path("rustviz-lib/src/helpers.js"))
    p.add_argument("--filter", default="")
    p.add_argument("--strokes-only", action="store_true")
    for name in ("combos","examples","generated","work","view","out"):
        p.add_argument("--"+name,required=True,type=Path)
    p.add_argument("--jobs",type=int,default=6)
    args=p.parse_args()
    (args.work/"edits").mkdir(parents=True,exist_ok=True)
    viewer=digest(args.viewer.read_bytes())
    driver=hashlib.sha256(Path(__file__).with_name("rv3_attachment_hir.rs").read_bytes()).digest()
    sysroot=sp.check_output(["rustc","--print","sysroot"],text=True).strip()
    counts=defaultdict(Counter)
    unread=Counter()
    jobs=[(root,f) for root in args.root for f in sorted(root.rglob("*.rs.z")) if re.search(args.filter,str(f))]
    if not jobs:
        raise ValueError("empty set")
    with ProcessPoolExecutor(args.jobs,mp_context=multiprocessing.get_context("fork")) as pool, \
            args.out.with_suffix(".jsonl").open("w") as log:
        for group,issues,stats,unknown in pool.map(process,jobs,chunksize=3):
            counts[group].update(stats)
            counts[group]["figures with findings"]+=bool(issues)
            unread.update(unknown)
            for issue in issues:
                print(json.dumps(issue,ensure_ascii=False),file=log,flush=True)
    with args.out.with_suffix(".unread").open("w") as out:
        for (k,s),n in unread.most_common():
            print(n,k,s,sep="\t",file=out)
    print(json.dumps(counts,sort_keys=True,indent=2))
    if unread or any(c["figures with findings"] for c in counts.values()):
        sys.exit(1)
