"""Check every changed CP64 word or joined order against separate rustc dumps.
Producer data only picks changed panels. Test expected points on original sources.
"""
import re,sys,os,json,csv
from read import get,Path,collections
B=Path(os.environ['RUNDIR'])/'big'
T=Path(__file__).with_name('phase64-anchors.tsv')
base=B/"phase64-mir"
def points(stem, stage='nll.0'):
    bb=None
    items={}
    for line in (base/(stem+'.'+stage+'.mir')).read_text().splitlines():
        if m:=re.fullmatch(r"    bb(\d+)(?: \(cleanup\))?: \{",line):
            bb,n=int(m[1]),0
        elif line=="    }":
            bb=None
        elif bb is not None and re.match(r"^        \S",line):
            part=line.split('//',1)[0].strip()
            if part:
                items[bb,n]=part
                n+=1
    return items
def checked(name,point,text):
    print(name,point,text,sep='\t')
calls=[
 ("crfix2_twophase_multirow",6,(3,7),(4,0)),
 ("known_bugs/1717_two_phase_multiline",12,(1,9),(2,0)),
 ("known_bugs/1717_two_phase_multiline",15,(3,9),(4,0)),
 ("reference_two_phase_reservation_1861",5,(3,10),(4,0)),
 ("rv3_facts_review_1833",43,(3,7),(4,0)),
 ("rv3_issues/1621_two_phase_push_len_b",5,(1,9),(2,0)),
 ("rv3_issues/1717_two_phase_multiline_remove",4,(3,8),(4,0)),
 ("p4_reference_segments",92,(0,5),(1,0)),
 ("nrfix2_twophase_repoint",38,(44,4),(45,0)),
]
changed=list(csv.DictReader(open(B/'cp64b-delta.tsv'),delimiter='\t'))
assert not (set(r['program']for r in changed)-{name+'.rs'for name,*_ in calls}
            -{'box_zst_drop_1608.rs','rv3_owner_lines_1852.rs'})
def mir_name(name):
    name=name.removesuffix('.rs')
    suffix={'p4_reference_segments':'reserve_field','rv3_facts_review_1833':'two_phase_rows'}.get(name,'main')
    return Path(name).name+'.'+suffix

for name,line,at,successor in calls:
    selected=[r for r in changed if r['program']==name+'.rs' and '@L'+str(line)+':' in r['mark']]
    assert len(selected)==2,(name,line,selected)
    assert set(r['change']for r in selected)=={"permutation"}
    assert all(r['hit']=='1'and r['old_hit']=='1'for r in selected)
    for row in selected:
        for k in ('explain','brief'):
            t=row[k]
            marker='len borrows ' if k=='explain' else 'Immutable borrow of '
            assert t.count(marker)==t.count(" ends ")==1 and t.index(marker)<t.index(' ends '),row
    p=points(mir_name(name))
    edge=(at[0],at[1]+1)
    match=re.fullmatch(r'(_\d+) = &(.+);',p[at])
    assert match and not match[2].startswith('mut '),(name,at,p[at])
    assert '::len(move '+match[1]+') -> [return: bb'+str(successor[0])+',' in p[edge],p[edge]
    for k in (at,edge):
        checked(name,k,p[k])
wanted={(r['program'],int(r['body']),int(r['index']))for r in csv.DictReader(T.open(),delimiter='\t')}
matched=set()
for line in (B/'b79h-keys.tsv').read_text().splitlines():
    suite,prev,status,name,body,ix,kind,*_=line.split('\t')
    assert (prev,status)==('missing','stated')
    matched.add((name,int(body),int(ix)))
    file=B/'v64b'/(name+'.rustc')
    import zlib
    details=next(x for x in map(json.loads,zlib.decompress(file.read_bytes()).splitlines())if x['body']==int(body))
    p=points(mir_name(name))
    e=details['events'][int(ix)]
    loc=tuple(e["at"])
    q=p[loc]
    if kind in ("Assignment","Reservation"):
        assert "&mut " in q,q
    elif kind in ("Activation","Move"):
        assert re.search(r'::(insert|remove|push)\(move _',q),q
    else:
        raise AssertionError(kind)
    checked(name+f' b{body} #{ix} '+kind,loc,q)
assert wanted==matched and len(wanted)==28
print('checked all',len(matched),'outer method keys and',len(calls),'separate shared inputs')
for name,at,operand,payload in [
  ("box_zst_drop_1608.run",(2,1),"(*_2)","Token"),
  ("box_zst_drop_1608.propagate",(2,2),"(*_3)","Token"),
  ("box_zst_drop_1608.replace",(1,3),"(*_1)","Token"),
  ("rv3_owner_lines_1852.zst",(1,3),"(*_1)","Token"),
  ("generic.choose",(1,2),"(*_1)","T"),
  ("generic.unpack",(0,1),"(*_1)","T"),
  ("same_name.main",(1,3),"(*_1)","Token"),
  ("same_name.main",(3,3),"(*_4)","String"),
  ("partial.parts",(3,1),"(*_2)","(Token, ())"),
]:
    q=points(name)[at]
    assert " = move "+operand+";" in q,(name,q)
    checked(name,at,q)
    if name=="partial.parts":
        ((k,w),)=[(k,x)for k,x in points(name).items()if "= move ((*_2).0: Token);"in x]
        checked(name,k,w)
    drops=[(k,x)for k,x in points(name,"ElaborateDrops.after").items()
           if "<Box<"+payload+"> as Drop>::drop(" in x]
    assert drops,name
    for k,x in drops:checked(name+" elaborated",k,x)
# The previous receipts should retain their reasons, endpoint and
# content except for the one claim that incorrectly inferred allocation.
shifted=surrounding=corrected=0
for x in map(json.loads,open(B/'b79h-claimdiff.jsonl')):
    if "claim"in x:
        assert (x["program"],x["body"],x["index"])==("rv3_owner_lines_1852.rs",16,17)
        assert x["claim"]["cites"][0]["quotes"]==[["b goes out of scope."],["b leaves scope."]]
        surrounding+=1
        continue
    a,p,old=x['before']
    ((b,t,new),)=x['after']
    assert t==p
    if x["program"]=="rv3_owner_lines_1852.rs":
        assert (x["body"],x["index"])==(16,16)
        assert a['reason']=='drop allocation' and b['reason']=='drop Box after a payload move'
        assert a["cites"][0]["quotes"][0][1]=='Rust frees the Box allocation for b without dropping its contents.'
        assert b["cites"][0]["quotes"]==[['Rust runs the Box destructor for b here.', 'The contents of b aren’t dropped.'], ['Box destructor for b runs.', 'No drop of b’s contents.']]
        a["reason"]=b["reason"]
        a["cites"][0]["quotes"]=b["cites"][0]["quotes"]
        corrected+=1
    else:
        for l,r in zip(a["cites"],b["cites"],strict=True):
            for s in ("explain","brief"):
                assert l[s][1]==r[s][1]
                l[s][0]=r[s][0]
        shifted+=1
    assert a==b,x
assert (corrected,shifted,surrounding)==(1,39,1)
print("One correction, exact position-only changes",shifted,"surrounding text only",surrounding)
