"""Read the drop decision behind each actual dot on the SVG.

Check the independent dump of post-elaboration MIR as well as the set
of values arriving on the selected entrance to a shared cleanup.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys
sys.path.insert(0, str(Path(__file__).resolve().parent))

root=Path(sys.argv[1]) if len(sys.argv)>1 else None

def below(field,place):
    return (field['local']==place['local'] and
            place['projection'][:len(field['projection'])]==field['projection'])


def intact_field(table,raw,index):
    """A tested prefix with all its move paths initialized at this entrance."""
    c=table['cleanup'][index]
    item=c['intact']
    field=item['place']
    path=field['projection']
    if (c['replaced'] or not c['in_parts'] or c['frequency']=='Never' or
        not path or not all('field' in f for f in path) or not below(c['whole'],field) or
        not below(field,c['place']) or c['place']==field or
        not any(q==field and tag in possible and c['place']['projection'][len(path)]=={'downcast':tag}
                for q,tag,possible in table['discriminants'][str(index)])):
        return False
    locations=table['locations']
    at=locations[c['at']]
    sites=[e for e in raw['events'] if e['k']=='DropSite' and e['place']==c['whole'] and
           e['at']==at and not e['replace'] and e['tracked']]
    if len(sites)!=1 or not item['inputs'] or [a for a,v in item['inputs']]!=[a for a,v in c['inputs']]:
        return False
    site=sites[0]
    for start,v in item['inputs']:
        if not v['present'] or v['partial'] or v['absent']:return False
        # Use the other compiler dump's move paths. A shared tail can
        # need a more specific answer than the one at the final join.
        if field in site['initialized'] and not any(below(field,p) for p in site['absent']):
            continue
        if 'Along' not in start:return False
        a,b=table['edges'][start['Along']]
        left,right=locations[a][0],locations[b][0]
        routes=[r for r in site['arrivals'] if r['via'][:2]==[left,right] and r['via'][-1]==at[0]]
        if not routes:return False
        for r in routes:
            parts=[x for x in r['parts'] if below(field,x['place'])]
            if not any(x['place']==field for x in parts) or any(x['absent'] or not x['init'] for x in parts):
                return False
    return True

def replaced_payload(body,table,w,r,old):
    """The unconditional receiver is an allocation. Require an actual
    conditional *payload* and independently walk both compiler paths."""
    from box_replacements import traces
    from drop_census import actual
    v=w['contents']
    p=v['place']
    target=w['place']
    assert w['destructor'] and w['frequency']=='Always' and not w['owner']
    assert old['of']['place']==target and target!=p and below(target,p)
    assert set(p['projection'][len(target['projection']):])=={'deref'}
    assert w['jump'] is None and v['frequency']=='Sometimes'
    assert [z for z,_ in v['inputs']]==[z for z,_ in w['inputs']]==[{'Before':w['at']}]
    at=table['locations'][w['at']]
    site,=[e for e in body['events'] if e['k']=='DropSite' and e['replace'] and e['at']==at]
    assert p in site['initialized'] and p in site['absent']
    assert any(z['glue'] and not z['cleanup'] and z['at']==at and actual(body,z)==p for z in body['runtime'])
    fork,=r['forks']
    assert traces(body,p,at,fork,{False,True})[0]==p
    return v['frequency']


def audit(key):
    d=json.loads(gzip.decompress((root/'pages'/(key+'.json.gz')).read_bytes()))
    c=d['checks']
    printed={int(k):v for k,v in (c.get("rows") or {}).items()}
    tables={w['body']:w for w in c['witnesses']}
    raw={b['body']:b for b in c['rustc']}
    marks=c['marks']
    counts=Counter();examples={};errors=[]
    def report(k,m,*extra):
        counts[k]+=1
        rec=[key,m,*extra]
        examples.setdefault(k,rec)
        if k.startswith('error '):errors.append([k,*rec])
    for b,table in tables.items():
        for i,w in enumerate(table['cleanup']):
            if 'intact' not in w:continue
            if not intact_field(table,raw[b],i):
                report('error incomplete field',None,b,i,w)
            else:report('confirmed intact field',None,b,i,w)
    for mid,j in marks['elements']:
        m=marks['list'][j]
        if m['kind']!='Dot':continue
        for b,part in m['reason']['parts']:
            if b not in tables:continue
            table=tables[b]
            for r in part['causes']:
                effect=r['data'].get('Event',{}).get('what',{}).get('Destruction')
                if not effect:continue
                kind='Member' if 'Part' in effect else 'Cleanup'
                if kind not in r['fact']:
                    report('error no witness',mid,r);continue
                id=r['fact'][kind]
                w=table['cleanup'][id]
                target=w['place']
                mode=w['frequency']
                def note(k):report(k,mid,b,id,w,effect)
                note('occurrences')
                if w['at']!=r['at']:note('error instruction')
                on=m['on']['Column']['places']
                exact=target in on
                if not exact and not any(q['local']==target['local'] and
                        target['projection'][:len(q['projection'])]==q['projection'] for q in on):
                    note('error other column')
                if target!=w['whole']:
                    note('field' if exact else 'on parent')
                if mode=='Never':
                    if not w['moves'] or w['replaced'] or not isinstance(effect,dict) or 'Moved' not in effect:
                        note('error unproved move')
                    elif sorted({printed[x[1]] if printed else x[1] for x in w['moves']})!=effect['Moved']['lines']:note('error move rows')
                else:
                    if w['replaced']:
                        old=effect['Old']
                        asserted=mode
                        if 'contents' in w:
                            asserted=replaced_payload(raw[b],table,w,r,old)
                            note('confirmed payload before replacement')
                        if w['owner']:
                            # A complete replacement can have a
                            # conditional test in its internal glue.
                            # Require both the exact drop site and a
                            # complete input on every way.
                            owner,asserted=w['owner']
                            if (owner!=w['whole'] or owner==target or old['of']['place']!=owner or
                                not w['owner_inputs'] or
                                not all(v['present'] and not v['absent'] and not v['partial'] for v in w['owner_inputs']) or
                                not any(e['k']=='DropSite' and e['place']==owner and e['at']==table['locations'][r['at']]
                                        and e['replace'] and e['tracked'] and owner in e['initialized']
                                        and not any(below(owner,x) for x in e['absent'])
                                        for e in raw[b]['events']) or asserted!='Always'):
                                note('error replaced owner')
                            else:note('complete owner with internal glue')
                        if old['frequency']!=('Always' if asserted=='Always' else 'Conditional'):note('error old')
                    elif kind=='Member':
                        p=effect['Part']
                        member=w['intact']['place'] if 'intact' in w else target
                        if not w['member'] or not target['projection'] or p['of']['place']!=member:
                            note('error wrong member')
                        if (p['frequency']=='Conditional')!=(
                            mode=='Sometimes' and 'intact' not in w or r['data']['Event']['may']):
                            note('error member certainty')
                        note('destruction of field')
                    elif (mode=='Sometimes')!=(effect=='IfPresent'):note('error conditional')
                    if not w['blocks']:note('error no block')
                    drops=[z for z in raw[b]['runtime'] if not z['cleanup'] and z['runtime'][0] in w['blocks']]
                    methods=[z['box'] for z in raw[b]['runtime_graph'] if not z['cleanup'] and
                             z['bb'] in w['blocks'] and z['box'] and z['at']==table['locations'][r['at']]]
                    if w['destructor']:
                        if any(q['place']==target or (q.get('pointer')or{}).get('place')==target for q in methods):
                            note('confirmed destructor call')
                        else:note('error destructor call')
                    elif any(z.get('place')==target for z in drops):note('confirmed by second compiler dump')
                    elif any((z.get('pointer') or {}).get('place')==target for z in drops):
                        note('confirmed through lowered pointer')
                    elif any(z.get('saved') and z['at']==table['locations'][r['at']] and
                            target=={'local':z['saved']['local'],'projection':[]} and
                            z['place']['projection']==['deref',{'downcast':z['saved']['state']},{'field':z['saved']['field']}]
                            for z in drops):note('confirmed through coroutine field')
                    elif any(z['at']==table['locations'][r['at']] and target['local']==1 and
                            z['place']['projection']==['deref',*target['projection']] and
                            len(target['projection'])>0 and 'field' in target['projection'][0] and
                            (raw[b]['vars'][1].get('frame') or {}).get('body')==b and
                            target['projection'][0]['field'] in raw[b]['vars'][1]['frame']['resources'] and
                            any(x['place']==target for x in raw[b]['vars'][1]['names']) for z in drops):
                        note('confirmed through captured field')
                    else:note('error block remapping')
                if w['jump']!=None:note('exit '+mode)
                if mode!=w['original']:note(w['original']+' to '+mode)
                if not w['inputs']:note('error no entrance')
                if w['original']=='Sometimes' and any('Along' in a for a,v in w['inputs']):
                    values=[v for a,v in w['inputs']]
                    any_value=any(v['present'] for v in values)
                    some_missing=any(v['absent'] or v['partial'] and not w['destructor'] for v in values)
                    variants=any(isinstance(q,dict) and 'downcast' in q for q in target['projection'])
                    need='Never' if not any_value else 'Sometimes' if some_missing or variants else 'Always'
                    if need!=mode:note('error entrance disagrees')
                if mode=='Never' and any(v['present'] for _,v in w['inputs']):note('error present before moved')
    return counts,examples,errors

if __name__=='__main__':
    keys=sorted(json.loads((root/'sources.json').read_bytes()))
    total=Counter();programs=Counter();examples={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,(root/'drop-paths.jsonl').open('w') as out:
        for counts,samples,bad in pool.map(audit,keys,chunksize=5):
            total.update(counts);programs.update(counts.keys())
            for k,v in samples.items():examples.setdefault(k,v)
            for entry in bad:print(json.dumps(entry,ensure_ascii=False),file=out)
    stats={k:[n,programs[k]] for k,n in total.most_common()}
    (root/'drop-paths.json').write_text(json.dumps(dict(cases=stats,examples=examples),indent=2,ensure_ascii=False)+'\n')
    print(root.name,'cleanup occurrences on',len(keys),'programs',sum(k.startswith('error')for k in stats),
          'error groups. Cases/programs',', '.join(f'{k} {n}/{p}'for k,(n,p)in stats.items()))
    if any(k.startswith('error') for k in stats):sys.exit(1)
