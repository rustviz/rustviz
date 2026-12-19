"""Keep compiler-created panic paths out of ordinary student predictions.

Follow the independent operation export from entry, stopping at any real
choice other than a two-way assertion with its own diverging reporter.
"""
import re
from collections import defaultdict

from rv3_inventory import loc


def reporter(b, block):
    if (not block.get("panic_target") or block.get("panic") or not block["real"]
            or block["cleanup"] or block["targets"] != block["checked_targets"]
            or any(not b["blocks"][k]["cleanup"] for k, _ in block["targets"])):
        return
    kind = (block.get("failure_macro") or "").removeprefix("debug_")
    expected = {"assert_eq_macro": {"AssertFailed"}, "assert_ne_macro": {"AssertFailed"},
                "assert_macro": {"Panic", "PanicFmt", "PanicDisplay"}}
    point = b["sites"][loc(block["end"])]
    if block["panic_target"] in expected.get(kind, ()) and point["macros"]:
        return tuple(point["callsite"])


def continuation(b, reports, split, side):
    test = b["sites"][loc(split["end"])]
    visited = set()
    while side not in visited:
        visited.add(side)
        bb = b["blocks"][side]
        if not bb["real"] or bb["cleanup"]:
            return False
        if side in reports:
            left, right = reports[side]
            a, z = test["callsite"]
            return left <= a < z <= right
        if bb.get("switch"):
            return False
        nexts = [k for k, _ in bb["targets"] if not b["blocks"][k]["cleanup"]]
        if len(nexts) != 1:
            return False
        side, = nexts
    return False


def after_checks(b, reports):
    seen = set()
    bb = 0
    result = {}
    checks = []
    while bb not in seen:
        seen.add(bb)
        block = b["blocks"][bb]
        if not block["real"] or block["cleanup"]:
            break
        if checks:
            result[bb] = tuple(checks)
        successors = [k for k, _ in block["targets"] if not b["blocks"][k]["cleanup"]]
        if block.get("switch"):
            if len(successors) != 2 or len(set(successors)) != 2:
                break
            passing = [k for k in successors if not continuation(b, reports, block, k)]
            if len(passing) != 1:
                break
            checks.append((bb, passing[0]))
            successors = passing
        if len(successors) != 1:
            break
        bb, = successors
    return result


unwind = re.compile(r"\b(?:on unwind,|if (?:this|the) (?:call|panic) unwinds\b|during unwind cleanup\b)", re.I)
report_only = re.compile(
    r"\b(?:If|and) this (?:debug_)?assert(?:_eq|_ne)?! fails, "
    r"(?:(?:the )?(?:(?:im)?mutable )?(?:re)?borrow\b.{0,128}?\bends\b"
    r"|(?:there are )?no more direct uses|Rust drops this temporary|this temporary dropped)", re.I)


def inspect(d):
    generated = set()
    sources = defaultdict(list)
    for owner, b in d.bodies.items():
        reports = {i: span for i, block in enumerate(b["blocks"]) if (span := reporter(b, block))}
        if not reports:
            continue
        # A compiler-made if and both its condition and body map back
        # to the same invocation. A written nested if has its own span.
        for (body, lane), leg in d.legs.items():
            if (owner == body and leg[-1] in ("if", "else") and
                    leg[:2] == leg[4:6] == leg[8:10] and leg[:2] in reports.values()):
                generated.add((body, lane))
        common = after_checks(b, reports)
        for e in b["events"]:
            if e["k"] not in ("Move", "Borrow") or e["place"]["projection"]:
                continue
            pt = b["sites"][loc(e["at"])]
            sources[owner, e["place"]["local"], pt["line"], e["k"]].append(
                (e["at"], common.get(e["at"][0])))
    for m in d.marks:
        key = m.binding
        for style, words in enumerate(m.words):
            if unwind.search(words):
                d.flag(m, "cleanup-only narration", words, style)
            if report_only.search(words):
                d.flag(m, "generated assertion failure narrated", words, style)
            if not key:
                continue
            if m.role == "branch_line" and m.lane:
                part = key.body, m.lane.split("/")[-1]
                if part in generated:
                    d.stats["assertion lanes"] += 1
                    if re.search(r"\bthe (?:if|else) branch\b|skips the if body", words):
                        d.flag(m, "assertion described as written branch", part, style)
            if not sources or m.role not in ("dot", "call") or m.line != m.end or m.lane:
                continue
            kind = "Borrow" if m.role == "call" else "Move"
            evidence = sources.get((key.body, key.local, d.physical.get(m.line), kind), ())
            if len(evidence) != 1 or not evidence[0][1]:
                continue
            if kind == "Move":
                subject = re.escape(key.name)
                if not re.search(r"\b" + subject + r"(?:’s (?:value|resource) has moved| moved\b)", words):
                    continue
                d.stats["move after assertions"] += 1
                if re.match(r"(?:When |On this path, |If this assert)", words):
                    d.flag(m, "conditional move after assertion", evidence, style)
            else:
                d.stats["borrow after assertions"] += 1
                if "other branch diverges" in words:
                    d.flag(m, "assertion diverging alternative", evidence, style)
