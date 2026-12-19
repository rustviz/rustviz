"""Trace lost hover entries, including hidden ones, without treating IDs as claims.

Re-open both complete drawings. A quote match means that the old pairing
of Explain and Brief can still be found at a single pointer. A witness
match is weaker, as multiple ownership events can share the same point.
This inventory gives no credit to either. Keep alternatives and text so
that replacement and withdrawal can be checked independently.
"""
from collections import defaultdict,Counter
from pathlib import Path
import csv,gzip,json,os,runpy,sys
src=runpy.run_path(str(Path(__file__).with_name("release-output.py")))
B,old,new,dest,base,load,marks,difference,props=map(src.get,
    ('B','old','new','dest','base','load','marks','difference','props'))
flag_names={'mark removed','tooltip removed','lost hit'}
def quote(h,txt):
    return all(w and w in t for w,t in zip(txt,h['words'],strict=True))
def lost(data):
    f=data['program']
    p=data['suite']+'-' if data['suite'] in ('generated','examples')else ''
    before,after=[marks(*load(b,p+t,Path(f+'.z')))for b,t in ((base,old),(B,new))]
    results={}
    for k,doc in before.items():
        flags=difference(doc,after.get(k,{}))
        if set(flags)&flag_names:
            results[k]=(doc,flags)
    assert {k for k in results}=={(r['mark'],r['occurrence'])for r in data['details']
                                    if flag_names.intersection(r['changes'])}
    previous={v['read']['target']:v for v in before.values()if v['read']}
    visible=[(k,m['read'])for k,m in after.items()if m['read'].get('hit')]
    index=defaultdict(list)
    for k,m in after.items():
        for row in m['proof']:
            index[tuple(row[:2])].append((k,m,row))
    for k,(m,flags) in results.items():
        r=m['read']
        hit=bool(r.get('hit'))
        rec=dict(suite=data['suite'],program=f,id=k,kind=props(m),flags=flags,
                 visible=hit,old=r,quotes=[],claims=[])
        if not r:
            assert not m['proof']
            rec['status']='no prior tooltip'
            yield rec
            continue
        rec['quotes']=[(key,h['target']) for key,h in visible if quote(h,r['words'])]
        own=previous[r['from_target']] if 'from_target'in r else m
        for row in own['proof']:
            found=[(key,h['target'])for key,h in visible if quote(h,row[5:7])]
            alternatives=[]
            for key,q,s in index[tuple(row[:2])]:
                peers=[h['target']for _,h in visible if quote(h,s[5:7])]
                alternatives.append([key,s,peers])
            rec['claims'].append(dict(before=row,quotes=found,candidates=alternatives))
        if rec['quotes']:status='same reading'
        elif not rec['claims']:status='no direct proof'
        elif all(t['quotes']for t in rec['claims']):status='each prior proof quoted'
        elif all(t['quotes']or any(k[2] and k[1][2]==t['before'][2] for k in t['candidates'])for t in rec['claims']):
            status='quotable same kind at witness'
        elif all(t['quotes']or any(k[2]for k in t['candidates'])for t in rec['claims']):
            status='quotable other kind at witness'
        elif all(t['quotes']or t['candidates']for t in rec['claims']):status='witness only'
        else:status='no match at witness'
        rec['status']=status
        yield rec
if __name__=='__main__':
    count=Counter()
    facts=Counter()
    inputs=set()
    with gzip.open(B/(dest+'-marks.jsonl.gz'),'rt')as stream, \
            gzip.open(B/(dest+'-lost.jsonl.gz'),'wt')as out, \
            open(B/(dest+'-lost.tsv'),'w')as brief:
        w=csv.writer(brief,delimiter='\t',lineterminator='\n')
        w.writerow(['suite','program','mark','occurrence','visible before','changes','matches','Brief before'])
        for line in stream:
            if not any(('"' + x + '"')in line for x in flag_names):continue
            data=json.loads(line)
            for rec in lost(data):
                inputs.add((rec['suite'],rec['program']))
                count[rec['visible'],rec['status']]+=1
                facts[rec['visible'],rec['status'],rec['kind']]+=1
                print(json.dumps(rec,separators=(',',':'),ensure_ascii=False),file=out)
                w.writerow([rec['suite'],rec['program'],*rec['id'],int(rec['visible']),
                            ', '.join(rec['flags']),rec['status'],rec['old'].get('words',['',''])[1]])
    print("Programs",len(inputs),"entries",sum(count.values()),"prior hits",sum(n for (h,s),n in count.items()if h))
    print(*sorted(count.items()),sep='\n')
    print(*sorted(facts.items()),sep='\n')
