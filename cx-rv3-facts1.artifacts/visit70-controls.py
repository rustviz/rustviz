"""Require both words and edges in the ordered ? and guard readings."""
from observe_case import Trial, replace, summary
from rv3_destruction import drops
from rv3_link_question_moves import question_moves
from rv3_link_result_relays import result_relays


def alter(x, target, style, new, why):
    marks = x.d.marks
    m = marks[target]
    both = list(m.words)
    both[style] = " ".join(p + s for p, s in new)
    x.reject([(marks, target, replace(m, words=both))], why + str(style))


def sequence(x, cite):
    target = x.claim[1][cite][0]
    for style, words in enumerate(x.b.by_target[target].words):
        head = "When ? succeeds, "
        assert words[0][0] == head and all(not p for p, s in words[1:])
        for n in range(len(words)):
            alter(x, target, style, words[:n] + words[n+1:], "missing clause ")
            if not n:
                continue
            seq = list(words)
            seq[n] = ("When ? takes the early exit, ", words[n][1])
            alter(x, target, style, seq, "competing condition ")
            swapped = list(words)
            swapped[n-1], swapped[n] = (words[n-1][0], words[n][1]), ("", words[n-1][1])
            alter(x, target, style, swapped, "order ")
        # Reconstruct the earlier incorrect spelling, including the case
        # change on the now-leading and the now-unqualified clause.
        k = 1 + style
        first, rest = words[:k], words[k:]
        s = first[0][1]
        end = [("", s[:1].upper() + s[1:]), *first[1:]]
        t = rest[0][1]
        if t.startswith("Store "):
            t = "s" + t[1:]
        alter(x, target, style, [(head, t), *rest[1:], *end], "move after receipt ")
    x.detach(cite)


flag = "exit_maybe_moved_1194"
pair = "try_reassign_1151"
success = Trial(drops, flag, 5, 30)
early = Trial(drops, flag, 5, 85)
assert success.claim[1][0][0] != early.claim[1][0][0]
sequence(success, 0)
early.detach(0)
early.wording("takes the early exit", "succeeds", 0)
for k in (17, 19, 32):
    success.change(k, "move_out", [])
sequence(Trial(question_moves, flag, 5, 11), 3)
sequence(Trial(question_moves, pair, 13, 3), 3)

# These have separate headings. A change that preserves both clauses
# under the same condition must still get the chronology right.
for name, owner, key, a, z in [(pair, 7, 1, 4, 3), (flag, 10, 14, 2, 3)]:
    x = Trial(question_moves, name, owner, key)
    r, s = (x.claim[1][j] for j in (a, z))
    assert r[0] == s[0]
    for style, words in enumerate(x.b.by_target[r[0]].words):
        i, m = r[1+style]
        j, n = s[1+style]
        assert i + m <= j
        alter(x, r[0], style, words[:i] + words[j:j+n] + words[i+m:j] + words[i:i+m] + words[j+n:],
              "extraction after use ")

x = Trial(result_relays, "match_guard_temporary_1167", 5, 20)
for c in x.claim[1][-2:]:
    for style, words in enumerate(x.b.by_target[c[0]].words):
        k, width = c[1+style]
        assert width == 1 and "borrow of s ends" in words[k][1]
        alter(x, c[0], style, words[:k] + words[k+1:], "missing guard end ")
        alter(x, c[0], style, words[:k] + [words[k]] + words[k:], "extra end ")
        for j in (k - 1, k + 1):
            fake = list(words)
            fake[j], fake[k] = fake[k], fake[j]
            alter(x, c[0], style, fake, "guard end out of order ")
        changed = list(words)
        changed[k] = (words[k][0], words[k][1].replace("of s", "of *s"))
        alter(x, c[0], style, changed, "wrong loan ")
for prop, val in (("loan", 2), ("imaginary", True), ("successor", [7, 0]), ("at", [6, 12])):
    x.change(19, prop, val)
exit_point = [[6, 14], 1]
exits = x.raw["region_exits"]
assert exit_point in exits
x.reject([(x.raw, "region_exits", [q for q in exits if q != exit_point])], "missing exit")
summary()
