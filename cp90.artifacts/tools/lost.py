"""lost.py OLD_PAGES NEW_PAGES [N] : marks whose old text told something of a kind (a borrow, its end, a move, a drop, a scope's end)
that the new one doesn't. Kinds are grouped, so a new wording isn't a loss."""
import glob, json, os, re, sys, collections
G = {"borrow": "BorrowMade LoopKeeps SameReference StillBorrows ItBorrows HolderBorrows KeepsBorrowed ArmGets IfMatches MayComeFrom CanKeep ResultBorrows ResultInto CallerGetsFrom CallerGetsRef CopiedToCallerBorrowed ForResult IfReturned GoesOnInCaller Borrowed Restricted IsReference IsBorrowing HoldsBorrowing ComesFromOneOf StaysBorrowed PointsTo ItCatches HoldsClosure",
     "end": "BorrowEnds MayEnd NotBorrowedAfter AllEnd Happens NotUsedAfter", "move": "Moves CantUseAfter Goes GoesAlong GoesWithIt PartMoves Arrives NextMoves MovedOut MayLack PartsMovedOut CantUse ResultMovesInto Gets",
     "copy": "CopiedTo CopiedToCaller CopiedIntoNew CopiedIntoClosure Indexes CopiedFromInside Goes Arrives Gets Reads", "drop": "ItsDropped DroppedIfThere LeftDropped LeftDroppedIfAny PartDropped TemporaryDropped TemporaryLeft TemporaryMaybe RestDropped DroppedIfNeeded IfScopeEnds Old",
     "scope": "OutOfScope PartOutOfScope IfScopeEnds", "change": "Changes ChangesThrough ChangesBehind ChangesInside", "barred": "Barred DeadCodeCounts"}
of = collections.defaultdict(set)
for g, ks in G.items():
    for k in ks.split(): of[k].add(g)
def read(f):
    out, cur, text = {}, None, ""
    for l in open(f, errors="replace"):
        if l.startswith("## "): cur = l[3:].split(" [")[0].strip()
        elif l.startswith("trial: "): text = l[7:].strip()
        elif l.startswith("claims: "):
            ks = set()
            for s in json.loads(l[8:]):
                c = s["claim"]
                while True:
                    t = c if isinstance(c, str) else next(iter(c))
                    if t == "May": c = c[t]; continue
                    if t in ("FromLine", "When"): c = c[t]["claim"]; continue
                    break
                ks |= of[t]
                if t == "OutOfScope" and isinstance(c[t].get("drops"), dict) or t == "OutOfScope" and c[t].get("drops") == "Value": ks.add("drop")
            out[re.sub(r"_(gray|uninit)", "", cur)] = (ks, text)
    return out
n, ex, marks = collections.Counter(), collections.defaultdict(list), 0
for f in sorted(glob.glob(sys.argv[2] + "/*.txt")):
    o = os.path.join(sys.argv[1], os.path.basename(f))
    if not os.path.exists(o): continue
    a, b = read(o), read(f)
    for i, (ks, t) in a.items():
        if i not in b and not any(k.split(":")[0] == i.split(":")[0] for k in b): marks += 1; continue
        got, text = b.get(i) or next(v for k, v in b.items() if k.split(":")[0] == i.split(":")[0])
        for g in ks - got:
            kind = (re.search(r"@L[\d-]+:(\w+)", i) or [0, "?"])[1]
            n[g, kind] += 1; ex[g, kind].append((os.path.basename(f)[:-4], i.split(":")[0], t[:150], text[:150]))
print("marks that are gone (or have another place):", marks)
import random; random.seed(1)
for k, c in n.most_common():
    print(f"\n{c:5} {k}")
    for e in random.sample(ex[k], min(int(sys.argv[3]) if len(sys.argv) > 3 else 3, c)): print("     ", *e, sep=" | ")
