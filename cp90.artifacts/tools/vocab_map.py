import sys,re
M={1:"Holds IsReference HoldsBorrowing IsBorrowing Is ThisIs LoopItems ComesFromOneOf KeepsBorrowed ClosureBorrows",2:"CanChange NotMut OnlyReads",3:"Borrowed Restricted",
4:"MovedOut CantUse MayLack PartsMovedOut StillUsable TemporaryPart",5:"Barred",6:"NoValue NotInScope GuardReads",7:"OtherPathBeside",
8:"GetsResult HoldsNow OwnsNow GetsNew GetsFromResult GetsNext NextMoves Completed WaitsForLet GetsValueOf Gets ResultMovesInto Goes Arrives NextElement HoldsClosure ClosureAt NewReference",
9:"Passed",10:"Moves",11:"CopiedTo CopiedToCaller CopiedIntoNew CopiedIntoClosure CopiedFromInside",12:"CantUseAfter",
13:"BorrowMade ItCatches",14:"BorrowLasts LoopKeeps CanKeep ArmGets IfMatches",15:"ItBorrows HolderBorrows StillBorrows StaysBorrowed MayComeFrom",16:"ResultInto CallerGetsFrom ResultBorrows CopiedToCallerBorrowed CallerGetsRef GoesOnInCaller",
17:"BorrowEnds Happens NotBorrowedAfter MayEnd AllEnd",18:"PointsTo SameReference",19:"Reads Indexes",20:"Changes ChangesThrough ChangesBehind ChangesInside",
21:"OutOfScope IfScopeEnds",22:"DroppedIfThere TemporaryDropped RestDropped LeftDropped LeftDroppedIfAny TemporaryMaybe TemporaryLeft DroppedIfNeeded",23:"Old",24:"ItMovedOut NothingLeft MovedBefore PartMovedBefore",
25:"GetsAsPart GoesWithIt PartOutOfScope CameWith GoesAlong BelongsTo OnlyThisEnds",26:"CallerGetsThis CallerGetsResult ResultGoesOn ResultIsTemporary",27:"Next Tested",28:"Static WayNeverRuns PathEnds",
0:"NotUsedAnyMore ClosureDoes OneMore NotCloned NeverGetsValue"}
of={k:n for n,ks in M.items() for k in ks.split()}
tot={}; un=[]
for l in open(sys.argv[1]):
    m=re.match(r"\s*(\d+)\s+(\d+)\s+(\w+) ",l)
    if not m or 'kinds' in l[:12]: continue
    k,c=m[3],int(m[1])
    if k not in of: un.append((k,c)); continue
    tot.setdefault(of[k],[]).append((k,c))
al=sum(c for v in tot.values() for _,c in v)
for n in sorted(tot): print(n,sum(c for _,c in tot[n]),f"{100*sum(c for _,c in tot[n])/al:.1f}%",[k for k,_ in tot[n]])
print("unmapped",un,"sum",al)
