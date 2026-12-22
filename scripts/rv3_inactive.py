"""Check a bypass caption against the independently exported HIR leg."""
import re
from dataclasses import replace


def choices(d, m):
    if not m.lane:
        return
    # A shared column can have two declarations, but the selected arm is
    # a property of the enclosing body. No claim here about which value
    # is present on the line.
    owners = {m.binding.body} if m.binding else {b.body for b in d.declared.get(m.handle, ())}
    if not owners and m.column.startswith("r#") and d.columns.get(m.handle) == m.column:
        # HIR interns the identifier without its raw prefix. Require
        # the complete spelling at the declaration in the source.
        written = m.column.rstrip("₀₁₂₃₄₅₆₇₈₉")
        owners = {b.body for b in d.bindings.get(written[2:], ())
                  if d.source[b.start:b.stop] == written.encode()}
    if len(owners) != 1:
        return
    owner = owners.pop()
    tag = m.lane.rsplit("/", 1)[-1]
    leg = d.legs.get((owner, tag))
    if not leg:
        return
    hid, num = map(int, tag.split("."))
    role = leg[-1]
    overlap = m.line < leg[3] and m.end > leg[2]
    if role == "matched":
        # The successful let-else is exported at the end of the
        # statement. A slant from a one-row fork to the next row can
        # bypass that same-row block. A later stretch cannot.
        other = d.legs.get((owner, f"{hid}.0"))
        if not other or other[-1] != "else-block":
            return
        if m.line > leg[3] or (m.line == leg[3] and other[2] < other[3]):
            return
    title = d.source[leg[4]:leg[5]]
    assertion = role in {"if", "skip", "else"} and re.match(
        rb"(?:[a-zA-Z_0-9]+::)*(?:debug_)?assert(?:_eq|_ne)?\s*!", title)
    targets = {"skip": "if body", "else": "if body", "loop-exit": "loop body",
               "matched": "else branch", "short-circuit": "right operand"}
    if role == "if" and (other := d.legs.get((owner, f"{hid}.1"))) and other[-1] == "else":
        targets["if"] = "else branch"
    if not overlap and not assertion and role in targets:
        return [f"This path skips the {targets[role]}."]
    if role == "match":
        arms = [f"match arm {num+1}"]
        # A guarded arm includes both source fragments. An ordinal
        # remains valid when the pattern would be ambiguous or long.
        item = d.source[leg[8]:leg[9]].decode()
        guards = [d.source[a:z].decode() for a, z, _, _, b, s, i, *_ in d.hir["guard"]
                  if (b, s, i) == (owner, hid, num)]
        if len(guards) == 1:
            item += " if " + guards[0]
        if len(guards) <= 1:
            arms.append(f"the {item} arm")
    elif assertion:
        arms = ["the assertion"]
    else:
        scope = {"while": "loop body", "else-block": "else branch", "if": "if branch",
                 "rhs": "path that evaluates the right operand", "else": "else branch",
                 "skip": "path that skips the if body", "matched": "successful match",
                 "loop-exit": "loop exit", "short-circuit": "short-circuit path"}
        if role not in scope:
            return
        arms = ["the " + scope[role]]
    if overlap:
        return [f"This line tracks {m.column} in {arm}." for arm in arms]
    return [f"This line skips code outside {arm}." for arm in arms]


def inspect(d, m, element):
    # Both adjoining arms of a bevel constrain what can be said
    # about that piece. Use source rows, including any hidden lines.
    if element.get("data-rv-part") in {"bevel1", "bevel2"}:
        parts = [dict(s.split('=', 1) for s in token.split(';') if '=' in s)
                 for token in element.get("data-rv-mark", "").split()]
        for token in parts[1:]:
            if (token.get("k") == "stroke" and token.get("g") == m.lane
                    and all(token.get(k) == parts[0].get(k) for k in ("b", "h", "g"))):
                a, z = int(token["r"]), int(token["e"])
                if a < z and (a == m.end or z == m.line):
                    m = replace(m, line=min(m.line, a), end=max(m.end, z))
    # A dashed leg can carry a different, independently checked event.
    # Only judge the structural claim. Every old colour claim fails.
    for style, text in enumerate(m.words):
        if not text or not re.match(
                r"(?:Gray lines |This line (?:is outside |skips code outside |tracks )|This path skips )", text):
            continue
        expected = choices(d, m)
        if not expected or text not in expected:
            d.flag(m, "inactive path caption", [d.leg(m), expected], style)
        else:
            d.stats["inactive path captions"] += 1
