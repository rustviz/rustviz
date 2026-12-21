"""Identify a missing cut after a tail match inside an else block.

Use the independently reconstructed legs, real edges, move events and
before/after dataflow sets. Neither the displayed state nor the words
select a cut. The ordinary paint comparison still judges the result.
"""


def payload(reader, place, arm, end):
    """A single non-Copy payload take must reach this arm's result."""
    takes = []
    for q, ops in reader.ops.items():
        if q not in reader.site:
            continue
        a, z = reader.site[q][:2]
        if not arm[8] <= a < z <= arm[9]:
            continue
        for op in ops:
            if (op["k"] != "Move" or op.get("copy_type") or not op.get("move_out")
                    or str(op["place"]["local"]) != place[0]):
                continue
            path = op["place"]["projection"]
            if (len(path) != 2 or not isinstance(path[0], dict) or not isinstance(path[1], dict)
                    or "downcast" not in path[0] or "field" not in path[1]
                    or not reader.dominates(q, end)):
                return None
            slot = place + ("v" + str(path[0]["downcast"]), str(path[1]["field"]))
            bit = reader.f.places.get(slot)
            variant = reader.f.places.get(slot[:-1])
            if not bit or not variant or slot[:-1] not in reader.f.variants:
                return None
            available, gone = reader.f.at(q)[:2]
            after, consumed = reader.f.at(q, True)[:2]
            if (not available & bit or gone & bit or after & bit
                    or not consumed & bit):
                return None
            takes.append((variant, bit))
    if len(takes) == 1:
        return takes[0]


def nested_match(reader, mark):
    outer = reader.d.leg(mark)
    if (not outer or outer[-1] != "else" or mark.role != "branch_line"
            or mark.end != outer[3] or not mark.binding):
        return None
    place = reader.identity(mark)
    if not place or len(place) != 1 or reader.f.shape.get(place) != "enum":
        return None
    tails = set(reader.d.hir.get("tail", ()))
    arms = [arm for arm in reader.f.legs.values()
            if arm[-1] == "match" and arm[4:8] in tails and arm[7] == mark.line
            and outer[0] <= arm[4] < arm[5] <= outer[1]]
    if len(arms) != 2 or arms[0][4:8] != arms[1][4:8]:
        return None
    ends = {}
    for arm in arms:
        exits = reader.arm(arm)[2]
        if len(exits) != 1:
            return None
        end, = exits
        if len(reader.edges[end]) != 1:
            return None
        ends[end] = arm
    if len(ends) != 2 or set(ends) != reader.arm(outer)[2]:
        return None
    joins = {t for q in ends for t in reader.edges[q]}
    if len(joins) != 1:
        return None
    join, = joins
    # Another outer branch can reach the very same join. Require both
    # relevant histories *inside* the selected arm before using that cut.
    if not reader.incoming[join] - set(ends):
        return None
    outcomes = {reader.predict(place, q, True, join): q for q in ends}
    if set(outcomes) != {"full", "uninit"}:
        return None
    moved = outcomes["uninit"]
    part = payload(reader, place, ends[moved], moved)
    root = reader.f.places.get(place)
    if not part or not root:
        return None
    variant, bit = part
    ready, absent = reader.f.at(outcomes["full"], True)[:2]
    empty, taken = reader.f.at(moved, True)[:2]
    possible, missing = reader.f.at(join)[:2]
    # On an excluded variant rustc can clear both initialization bits.
    # Require an available owner on the clean exit. Its payload is
    # either present with its variant or excluded with it. Only the
    # other exit supplies the actual move.
    if (not ready & empty & possible & root or (absent | taken | missing) & root
            or absent & (variant | bit)
            or bool(ready & variant) != bool(ready & bit)
            or not empty & variant or empty & bit or not taken & missing & bit):
        return None
    return [(join, False)]
