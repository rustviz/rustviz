"""Census displayed iterator captions, then verify final names on the underlying switch.
Use actual browser readings for frequency, compiler facts for the scope and line.
"""
from observe_case import *
from read import get,files
from rv3_paths import direct_outcome,loop_result,nested_iterator,exhaustion_prefix
from rv3_inventory import loc
import csv,re,collections
old,new=sys.argv[1:3]
named=re.compile(r'(?:the (?:inner loop|loop on L\d+) runs out of items|(?:L\d+’s|the inner) iterator ends)')
plain='When the loop runs out of items, '
out=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
out.writerow('suite program build body mark switch next span selected caption'.split())
for baseword in ('','examples-','generated-'):
 for tag in (old,new):
    root=base/(baseword+tag)
    rb.args.examples=base/'examples'
    for hit in files('hit-'+baseword+tag):
        name=str(hit.relative_to(base/('hit-'+baseword+tag)))[:-2]
        suite=baseword[:-1] or (name.partition('/')[0] if name.startswith(('book/','combos/')) else 'corpus')
        counts[suite,tag,"files"]+=1
        printed=False
        for k,row in get(hit)['list']:
            for style,words in enumerate(row['words']):
                if plain in words:case='plain'
                elif named.search(words):case='named'
                else:continue
                printed=True
                counts[suite,tag,case,"readings",style]+=1
                if row.get('hit'):counts[suite,tag,case,"reached",style]+=1
        if not printed:continue
        f=root/(name+'.z')
        data=get(f)
        d=rb.Drawing(root,f)
        for r in data['audit']['records']:
            text=r['explain']
            if not (plain in text or named.search(text)):continue
            b=Body(d,d.bodies[r['body']],[])
            primary=r
            if r["fact"]["kind"]=="Caption":
                primary=data["audit"]["records"][r["fact"]["label"]["Related"]["original"]]
                assert primary["body"]==r["body"]
            arm=primary["arm"]
            edges=[(s,e) for s,e,label in (primary["cue"] or {}).get("All",[])
                   if label.get("Enum",{}).get("choice")=={"Next":"None"}]
            if edges:arm=" -> ".join(edges[-1])
            assert arm,(name,r["mark"],r["fact"]["kind"],r["cue"])
            k,z=map(int,re.findall(r'bb(\d+)\[',arm))
            c=direct_outcome(b,k,z)
            assert c and c[1]=='None',(name,r['mark'],arm,c)
            source=loop_result(b,c)
            assert source is not None,(name,r['mark'],c)
            header=nested_iterator(b,c)
            if tag==new or named.search(text):
                expected=exhaustion_prefix(b,c)
                for col in ('explain','brief'):
                    s=r[col]
                    assert expected in s or header and header[1]+" ends" in s,(name,r['mark'],expected,s)
            counts[suite,tag,'proofs','nested' if header else 'single']+=1
            out.writerow([suite,name,tag,b.body,r['mark'],arm,loc(b.events[source]['at']),b.site(source)['callsite'],header,text])
for k in sorted(counts,key=str):print(k,counts[k],file=sys.stderr)
