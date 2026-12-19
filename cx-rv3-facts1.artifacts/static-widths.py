"""Compare every known affected figure. Inspect headers, declaration dots and body IDs.

Use the version immediately preceding static declarations as the baseline so
that this check detects collateral damage to unrelated text individually.
"""
from read import *
import csv
from collections import Counter
B=Path(os.environ["RUNDIR"])/"big"
old,new=sys.argv[1:3]

def summary(file):
    d=get(file)
    svg=ET.fromstring(d["timeline_panel"])
    code=ET.fromstring(d["code_panel"])
    static=[]
    others=Counter()
    found=set()
    declarations=[r for r in d['audit']['records'] if r['fact']['kind']=='StaticInit']
    dots=[]
    for key in declarations:
        f=key['fact']
        body=key['body']
        label=f['dest']['name']
        assert f['dest']['id']=={'local':0,'projection':[]}
        assert body not in found
        found.add(body)
        hs=[n for n in svg.iter() if n.get('data-hash')==str(f['hash'])]
        hdr,=[n for n in hs if n.get('data-rv-kind')=='header']
        dot,=[n for n in hs if n.get('data-rv-kind')=='dot' and n.get('data-rv-id')==key['mark']]
        assert hdr.get("x")==dot.get("cx")
        assert hdr.get('data-rv-var')==dot.get('data-rv-var')
        title=label+", "+("mutable" if f['mutable'] else "immutable")+" static"
        assert all(html.unescape(hdr.get('data-tooltip-'+s,''))==title for s in ('text','brief'))
        assert key['explain'] and key['brief']
        static.append(label+" L"+dot.get('data-rv-line'))
        dots.append((hdr,dot))
    for tree in (svg,code):
        for e in tree.iter():
            if not e.get("data-tooltip-text") or any(e in pair for pair in dots):continue
            a=html.unescape(e.get("data-tooltip-text"))
            b=html.unescape(e.get("data-tooltip-brief",""))
            others[e.get("data-rv-kind"),e.get("data-rv-line"),a,b]+=1
    return tuple(int(x.get("width").removesuffix('px')) for x in (svg,code)),static,others

count=Counter()
with (B/(new+'-static.tsv')).open('w') as out:
    table=csv.writer(out,delimiter='\t',lineterminator='\n')
    table.writerow(['program','before timeline px','after timeline px','before code px','after code px','static declarations','other removed','other added'])
    for f in files(new):
        part=f.relative_to(B/new)
        a=get(B/old/part)
        b=get(f)
        if all(a[k]==b[k] for k in ('timeline_panel','code_panel')):
            continue
        l,prior,left=summary(B/old/part)
        r,now,right=summary(f)
        count['changed']+=1
        count['declarations']+=len(now)
        count['other removed']+=sum((left-right).values())
        count['other added']+=sum((right-left).values())
        if not now or prior or left!=right:
            print(part,'before',prior,'after',now,'removed',left-right,'added',right-left)
        table.writerow([str(part)[:-2],l[0],r[0],l[1],r[1],', '.join(now),sum((left-right).values()),sum((right-left).values())])
print(dict(count))
