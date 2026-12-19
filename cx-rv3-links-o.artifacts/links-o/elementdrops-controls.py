"""A projected replacement with both a static site and runtime evidence."""
from observe_case import Trial, replace, summary
from rv3_link_o_elementdrops import only, replace as replacement, run


def probe(file, owner, site, runtime, test=None, *, actual=False):
    case = Trial(run, file, owner, runtime if actual else site,
                 expect="old indexed element dropped before the store")
    b = case.b
    n, k = site, runtime
    e = b.events[n]
    assert case.claim[0] == (n, k)
    q, via = replacement(b, n, k)
    w, ref, x, end = via[-4:]
    target = case.claim[1][1][0]
    m = b.by_target[target].m
    wrong = dict(local=0, projection=[])
    case.detach(1)
    case.wording("old element", "new element", 1)
    case.wording(q.text, "other[1]", 0)
    case.wording("before ", "after ", 1)
    case.wording(" ends", " starts", 2)
    if test:
        case.wording(*test, 1)
    for key, value in (("end", m.end+1), ("role", "title"), ("endpoints", m.endpoints[::-1])):
        case.reject([(case.d.marks, target, replace(m, **{key: value}))], key)
    if m.lane:
        case.reject([(case.d.marks, target, replace(m, lane=""))], "missing lane")
    for key in ("operation", "literal", "definition", "use"):
        case.reject([(case.d.hir, key, [])], "no " + key)
    case.change(n, "replace", False)
    case.change(n, "normal", [0, 0])
    case.change(n, "tracked", True)
    case.change(n, "glue_paths", [])
    case.change(n, "glue", False)
    case.change(n, "place", wrong)
    case.change(w, "place", wrong)
    case.change(w, "type", "Other")
    case.change(x, "move_out", [])
    case.change(x, "type", "Other")
    case.change(q.loan, "region", 99888)
    case.change(q.stage, "auto_ref", False)
    case.change(q.moved, "ordinal", 2)
    case.change(q.result, "callee", "std::ops::Index::index")
    case.change(q.result, "type", "&mut Other")
    case.change(q.result, "successor", [0, 0])
    case.change(end, "imaginary", True)
    case.change(end, "successor", [0, 0])
    loan = b.events[q.loan]
    case.reject([(b.raw["loans"][loan["loan"]], "place", wrong)], "BorrowSet receiver")
    case.reject([(b.raw["indexed"], str(loan["region"]), "")], "loan not live")
    call = b.blocks[b.events[q.result]["at"][0]]
    case.reject([(call["arguments"][1], "span", [0, 1])], "wrong index operand")
    case.reject([(call, "call_source", "Normal")], "ordinary method")
    case.reject([(b.blocks[e["at"][0]], "checked_targets", [])], "unchecked continuation")
    case.reject([(b.site(n), "span", [0, 1])], "wrong lhs")
    raw = only(r for r in b.raw["runtime"] if r["at"] == e["at"] and not r["cleanup"])
    block = only(g for g in b.raw["runtime_graph"] if g["bb"] == raw["runtime"][0])
    for key, value in (("place", wrong), ("glue", False), ("type", "Other"),
                       ("guard", {"switch": 1}), ("cleanup", True), ("runtime", [-1, 0])):
        case.reject([(raw, key, value)], "retained " + key)
    for key, value in (("op", "goto"), ("at", [0, 0]), ("cleanup", True), ("targets", [])):
        case.reject([(block, key, value)], "runtime block " + key)


probe("assign_unmodelled_place", 8, 50, 144)
probe("index_assign", 5, 290, 549, actual=True)
probe("copy_write_contract_1966", 6, 63, 238, ("*xs", "xs"))
probe("index_assign_through_ref", 4, 11, 26, ("*dst", "dst"), actual=True)
probe("element_write_in_arm", 3, 91, 301, ("c is true", "c is false"))
probe("element_write_in_arm", 3, 155, 311, ("else branch", "then branch"), actual=True)
probe("known_bugs/1642_projected_branch_writes", 5, 108, 261, ("Some arm", "None arm"))
probe("known_bugs/1642_projected_branch_writes", 5, 129, 252, ("matches None", "matches Some"), actual=True)
probe("try_reassign_1151", 10, 34, 104, ("? succeeds", "? fails"))
summary()
