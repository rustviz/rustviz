"""Match a failed test to its closed implicit leg or let-else block."""
from observe_case import Trial, replace, summary
from static_cases import runtime_rejected
from rv3_borrows import issue_store
from rv3_inventory import loc
from rv3_link_o_fallthrough import run, test
from rv3_observe import only

CLOSE = "implicit failure at the end of the if"
END_TEST = "implicit failure after testing the if condition"
BLOCK = "let-else failure block"


def check(name, owner, n, pos):
    a = Trial(run, name, owner, n, expect="loan ends on " + pos)
    b = a.b
    e = b.events[n]
    kind, (read, value, *via) = test(b, n)
    branch = b.blocks[e["at"][0]]
    target = a.claim[1][0][0]
    marks = a.d.marks
    m = marks[target]
    hir = a.d.hir
    a.detach(0)
    for attr, val in (("role", "arrow"), ("end", m.end + 1), ("line", m.line - 1),
                      ("endpoints", (m.handle, m.handle)), ("lane", ""),
                      ("lane", m.lane[:-1] + ("0" if m.lane[-1] == "1" else "1"))):
        a.reject([(marks, target, replace(m, **{attr: val}))], attr)
    a.wording("borrow of ", "borrow of another ", 0)
    a.wording(" ends", " starts", 0)
    a.wording(kind, "Some" if kind == "None" else "true", 0)
    for j in (0, 1):
        words = list(m.words)
        words[j] = "On this path, " + words[j].split(", ", 1)[1]
        a.reject([(marks, target, replace(m, words=words))], "vague heading")
    a.change(n, "place", dict(local=0, projection=[]))
    a.change(n, "successor", next(x for x in branch["targets"] if x != e["successor"]))
    a.change(n, "imaginary", True)
    i = only(k for k in b.kind["Borrow"] if b.events[k]["loan"] == e["loan"])
    q = b.events[i]
    a.change(i, "store", dict(local=0, projection=[]))
    a.change(i, "region", 999999)
    a.change(issue_store(b, i), "op", "Use")
    a.reject([(b.raw["loans"][q["loan"]], "at", e["at"])], "wrong origin")
    a.reject([(b.raw, "region_exits", [c for c in b.raw["region_exits"]
                                      if c != [e["successor"], e["loan"]]])], "no exit")
    a.change(read, "op", "Call")
    a.change(read, "copy_type", False)
    a.change(read, "ordinal", 1)
    a.change(value, "type", "Other")
    a.reject([(branch, "checked_targets", [e["successor"]])], "different checked edges")
    a.reject([(branch, "tested", dict(local=0, projection=[]))], "different test")
    nxt = b.sites[loc(e["successor"])]
    a.reject([(nxt, "callsite", [0, 0]), (nxt, "span", [0, 0])], "other destination")
    if kind == "None":
        a.change(value, "input", dict(local=0, projection=[]))
        a.change(value, "variants", [b.events[value]["variants"][0]])
        if via:
            a.change(via[-1], "type", "Other")
        else:
            a.reject([(hir, "use", [h for h in hir["use"] if h[:2] != tuple(b.site(value)["span"])])],
                     "other scrutinee")
    elif via:
        a.change(via[-1], "copy_type", False)
    else:
        a.reject([(hir, "application", [h for h in hir["application"]
                                        if h[:2] != tuple(b.site(value)["span"])])], "other Boolean call")
    if pos == BLOCK:
        a.reject([(hir, "failure", [])], "missing failure block")
        a.reject([(hir, "initializer", [])], "other initializer")
    else:
        a.reject([(hir, "if", [])], "other if")
        if kind == "None":
            a.reject([(hir, "test", [])], "wrong pattern")
    return a


check("holder_scrutinee_1447", 6, 34, CLOSE)
check("else_if_chain_in_left_arm_1539", 7, 11, CLOSE)
check("cn1_census_producers", 12, 20, BLOCK)
check("let_else_borrow_end_1408", 6, 16, BLOCK)
check("diverging_field_holder_1884", 7, 13, CLOSE)
check("downgraded_ref_unused_end_1571", 5, 16, END_TEST)
x = check("edition2024/cn2w2_producers_batch_b", 25, 15, BLOCK)
x.wording("created for m", "created for other")
x.wording("c is true", "c is false", 0)
x = check("pattern_ref_into_call_lenders_1368", 12, 37, CLOSE)
x.wording("of a1", "of b1", 0)
x = check("rv3_issues/1609_else_if_bool_no_else_b", 3, 14, CLOSE)
x.wording("a is false", "a is true", 0)

# Fixed inputs still have a checked alternative. Test each original
# negative for the exact guard, source and refusal of runtime wording.
for name, owner, n in [
    ("arm_ref_handoff_1333", 4, 12),
    ("bk1_book_pass", 13, 289),
    ("assign_block_reborrow_1486", 5, 22),
    ("iflet_call_value_borrow_row_1548", 6, 28),
    ("mut_ref_moved_in_arm_1416", 5, 7),
    ("assign_branch_reborrow_holder_1482", 6, 20),
    ("assign_branch_reborrow_holder_1482", 11, 27),
    ("edition2024/progen_1906_2711_42_oracle_borrowed", 11, 39),
    ("edition2024/progen_1906_2711_44_oracle_usable", 9, 39),
    ("rv3_v2_iterator_contents", 4, 165),
]:
    x = check(name, owner, n, CLOSE)
    if test(x.b, n)[0] == "false":
        runtime_rejected(x, "When c is false", "This path runs because c is false")
    else:
        runtime_rejected(x, "When Rust matches None", "This path runs because the value is None")
    if name == "iflet_call_value_borrow_row_1548":
        x.change(24, "aggregate", dict(x.b.events[24]["aggregate"], variant=0, name="None"))
        x.change(25, "move_out", [])
        x.reject([(x.d.hir, "argument", [])], "wrong constructor argument")
x = check("let_else_borrow_end_1408", 3, 8, BLOCK)
runtime_rejected(x, "When Rust matches None", "The None arm runs")
x = check("mut_ref_moved_in_arm_1416", 9, 12, CLOSE)
x.wording("c is true and c is false", "c is false", 0)
runtime_rejected(x, "When c is true and c is false", "Both tests take this path")
summary()
