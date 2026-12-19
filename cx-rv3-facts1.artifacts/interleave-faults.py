"""Challenge both complete event readings; fail on unexercised branches."""
import json,os,subprocess,sys
from pathlib import Path
B=Path(os.environ["B"])
tag=sys.argv[1]
fixture='arm_one_line_borrow_return_710.rs'
viewer=Path('rustviz-lib/src/helpers.js').read_text()
before="if (cursor === before.length) return merged.join(' ');"
assert viewer.count(before)==1
def run(label,code,bad):
    name=B/(tag+'-event-'+label+'.js')
    name.write_text(code)
    c=subprocess.run(['node','scripts/rv3_dot_centres.mjs',name,B/tag], text=True,
                     capture_output=True,env=dict(os.environ,FILTER=fixture))
    (B/(name.stem+'.log')).write_text(c.stdout+'\n'+c.stderr)
    row,=map(json.loads,c.stdout.splitlines())
    assert row['file']==fixture and row['insertedCount']==1
    assert c.returncode==int(bad)and len(row['misses'])==int(bad),(label,c.returncode,row)
    if bad:
        miss,=row['misses']
        assert miss["dot"].startswith("x@L4:dot:") and miss["shown"] and miss["short"]
    print(label,fixture,'complete readings rejected',len(row['misses']))
run('original',viewer,False)
for style in ('text','brief'):
    for label,expr in [('missing-call',"body.map(v => v[1])"),('missing-dot',"inserts"),
                        ('reverse','merged.reverse()'),('change',"merged.concat('Changed.')")]:
        after="if (cursor === before.length && attr === 'data-tooltip-"+style+"') return "+expr+".join(' ');\n                "+before
        run(style+'-'+label,viewer.replace(before,after),True)
