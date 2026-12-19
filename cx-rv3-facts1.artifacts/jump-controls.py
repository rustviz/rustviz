"""Exercise the jump checker without a producer witness, pins or claim credits.

Run after render + pointer tests. Each edit changes one of the reader's
inputs. Keep one style unaltered on every wording mutation.
"""
from observe_case import *
from rv3_jump_ends import *
from rv3_link_jumps import decisions
def obtain(name,tag):
    ex=name.startswith(('a1','a3','b0','a2'))
    gen=name.startswith('seed')
    rb.args.examples=Path(__file__).parent/"review51" if ex else base/"examples"
    root=base/(("review51-" if ex else "generated-" if gen else "")+tag)
    d=rb.Drawing(root,next(root.rglob(name+"*.rs.z")))
    inspect(d)
    return d
def body(d,owner):
    d.departures={}
    return Body(d,d.bodies[owner],list(pointer_targets(d)))
from dataclasses import replace
from rv3_link_exits import previous_break
from rv3_paths import loc


review=sys.argv[1]
suite=sys.argv[2] if len(sys.argv)>2 else review

def load(name):
    d=obtain(name,review if name[0] in "ab" else suite)
    assert not d.issues,d.issues
    assert d.stats["scope ends at a jump"], name
    counts["drawings"]+=1
    print("Reached",name,d.stats["scope ends at a jump"],d.stats["fallthrough after nested tests"])
    return d


def mutate(d,marks,expect,style=None):
    old=d.marks
    try:
        assert marks!=old
        d.departures={}
        d.marks=marks
        d.issues=[]
        inspect(d)
        assert any(q["issue"] in expect and (style is None or q["style"]==style)
                   for q in d.issues),(d.name,style,d.issues)
        if style is not None:
            assert all(q["style"]==style for q in d.issues),d.issues
    finally:
        d.marks=old
        d.issues=[]
        d.departures={}


arrival=["scope end at written jump","missing scope end at written jump"]
merge=["jump fallthrough condition"]


def select(d,label,line,text):
    key=only(i for i,m in enumerate(d.marks) if m.role=="dot" and m.column==label
             and m.line==line and m.hit and all(text in word for word in m.words))
    assert key is not None,(d.name,label,line,text)
    return key


def wording(d,label,line,before,after,expect=arrival):
    i=select(d,label,line,before)
    m=d.marks[i]
    for style in (0,1):
        marks=d.marks[:]
        words=m.words[:]
        words[style]=words[style].replace(before,after)
        marks[i]=replace(m,words=words)
        mutate(d,marks,expect,style)
        counts["word edits",style]+=1


def place(d,label,line,text,brace):
    i=select(d,label,line,text)
    m=d.marks[i]
    for change in (dict(line=brace,end=brace),dict(end=brace),dict(role="line"),
                   dict(endpoints=(None,None)),dict(hit=None),dict(column="wrong"),
                   dict(lane="999999.0")):
        marks=d.marks[:]
        marks[i]=replace(m,**change)
        mutate(d,marks,arrival)
        counts["mark edits",next(iter(change))]+=1


def premises(d):
    for k in d.bodies:
        b=body(d,k)
        for n,q in departures(b):
            l=b.events[n]["place"]["local"]
            if not b.v[l]["names"] or b.v[l]["source"]["lowering"]:continue
            assert list(endings(b,l)),(d.name,n,l)
            counts["compiler occurrences"]+=1
            def reject(container,key,value,reason):
                old=container[key]
                try:
                    assert value!=old
                    container[key]=value
                    fresh=body(d,k)
                    assert not any(i==n for i,jump in departures(fresh)),(d.name,n,q,reason)
                    counts["compiler edits",reason]+=1
                finally:
                    container[key]=old
            for p,bad in ((0,q[0]+1),(2,q[2]+1),(4,-1),(6,-1),(7,"return")):
                js=[(*r[:p],bad,*r[p+1:]) if r==q else r for r in d.hir["jump"]]
                reject(d.hir,"jump",js,"HIR "+str(p))
            reject(d.hir,"cycle",[],"cycle")
            reject(b.site(n),"ends_slot",0,"storage")
            reject(b.site(n),"macros",["generated"],"macro")
            reject(b.blocks[b.events[n]["at"][0]],"checked",False,"edge table")
            if q[-1]=="break":
                start,_=previous_break(b,n)
                reject(b.site(start),"span",[0,1],"write span")
                write=only(e for e in b.raw["events"] if e==b.events[start])
                assert write
                reject(write,"place",b.events[n]["place"],"write slot")
            else:
                edge=decisions(b,n,q)[-1]
                reject(b.blocks[edge[2]],"tested",None,"switch input")
                reject(b.blocks[edge[2]],"checked_targets",[],"switch edge")
                reject(b.sites[loc(b.blocks[edge[2]]["end"])],"span",[0,1],"arm")
                reject(b.blocks[b.events[n]["at"][0]],"targets",[],"back edge")


d=load("a13")
for label in ("n","s"):
    for line,condition,bad in ((7,"n == 3","n != 3"),(11,"n == 6","n != 6")):
        place(d,label,line,condition,14)
        wording(d,label,line,condition,bad)
        wording(d,label,line,"On each pass where "+("n != 3 and " if line==11 else "")+condition+", ","")
premises(d)
d=load("a14")
for label in ("s","n"):
    for initial,bad in (("When n <= 3 or n >= 6, ",""),("n >= 6","n > 6"),
                        ("n <= 3","n < 3"),(" or "," and "),("n <= 3","n > 3")):
        wording(d,label,12,initial,bad,merge)
    for initial,bad in (("n > 3","n <= 3"),("n < 6","n >= 6"),(" and "," or ")):
        wording(d,label,8,initial,bad)
    place(d,label,8,"n > 3",12)
premises(d)
d=load("a34")
for label in ("i","j","a","b"):
    wording(d,label,7,"i * j == 2","i * j != 2")
    place(d,label,7,"i * j",9)
premises(d)
d=load("vfix1_closure_break_in_loop")
place(d,"item",8,"i == limit",12)
wording(d,"item",8,"i == limit","i != limit")
premises(d)
d=load("loop_break_value_local")
wording(d,"j",21,"On each pass where n == 6","When n == 3 and n == 6")
place(d,"j",21,"n == 6",23)
premises(d)
d=load("issue_1909_named_lender")
for label in ("r","m2"):
    for old,bad in (("continue","break"),("L9","L8"),("when n > 0, ",""),("when n > 0","when n < 0")):
        wording(d,label,10,old,bad)
premises(d)
d=load("for_tuple_pattern_move")
place(d,"n",5,"On each pass",6)
premises(d)
d=load("seed97001_001728")
wording(d,"s5",20,"without initializing s5","after initializing s5")
wording(d,"s5",20,"continue at L14","break at L14")
wording(d,"s5",20,"s3.len() > 1, ","s3.len() == 1, ")
premises(d)
d=load("seed97001_002685")
for label in ("s7","h","j","i"):
    place(d,label,45,"m2.len()",46)
    wording(d,label,45,"m2.len()","m1.len()")
premises(d)
d=load("seed97001_002800")
wording(d,"v",47,"tests true","tests false")
premises(d)
d=load("seed97001_002738")
for label in ("r","m2"):
    wording(d,label,22,"On each pass where m2.len() > 2",
            "When (s.len() > 1) is false and m2.len() > 2")
premises(d)
print(counts)

# Two fields have their own terminal, one has only a lexical dot.
# Moving the owner alone must never satisfy this check.
for program,label,line,jump,test in [
    ("continue_drops_loop_locals_in_reverse_order","_first.0",12,12,"i == 1"),
    ("continue_outer_drops_inner_and_outer_iter_locals","_g_outer.0",13,13,"j == 0"),
    ("continue_outer_drops_inner_and_outer_iter_locals","_g_inner.0",15,13,"j == 0")]:
    root=base/(sys.argv[3] if len(sys.argv)>3 else suite)
    d=rb.Drawing(root,root/"combos"/(program+".rs.z"))
    inspect(d)
    which=["component scope at written jump"]
    assert not d.issues and d.stats["scope ends with parent at jump"]>=2,d.issues
    lead=f"On each pass where {test}, " if line==jump else f"On the continue at L{jump}, when {test}, "
    changes=[(lead,""),(lead,lead.replace("==","!=")),(lead,"On each pass, "),
             ("scope with "+label.split(".")[0]+".","scope with another.")]
    if line!=jump:
        changes.extend([(lead,"On each pass where "+test+", "),("continue at L","break at L"),
                        (lead,lead.replace(f"L{jump}",f"L{line}"))])
    for old,new in changes:
        wording(d,label,line,old,new,which)
    i=select(d,label,line,lead)
    m=d.marks[i]
    wrong=line+1
    for edit in [dict(line=wrong,end=wrong),dict(end=wrong),dict(role="line"),
                 dict(endpoints=(None,None)),dict(column=label+"x"),dict(lane="wrong")]:
        marks=d.marks[:]
        marks[i]=replace(m,**edit)
        mutate(d,marks,which)
        counts["field",next(iter(edit))]+=1
print(counts)
