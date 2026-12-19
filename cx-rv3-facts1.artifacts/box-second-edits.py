"""Extra HIR checks where the general physical-line edit is unavailable.
Keep the strict lint. Only a pre-existing diagnostic outside this body can
remain on the strict pass, identical to the unchanged input. Separately
require the whole program, with the read, to compile and resolve by id.
"""
from observe_case import *
from collections import Counter
import json,subprocess
tests=Path('rustviz-plugin/tests')
sysroot=subprocess.check_output(['rustc','--print','sysroot'],text=True).strip()
cmd=[base/'inspect/hir','--sysroot',sysroot,'--edition','2024','--crate-type','lib','--crate-name','proof','-Awarnings',
     '--emit=metadata','-o',base/'field-proof.rmeta','--error-format=json']
def compile(data,strict):
    return subprocess.run([*cmd, *(['-Dunreachable-code'] if strict else []),'-'],input=data,capture_output=True)
def diagnostics(p):
    for row in map(json.loads,p.stderr.splitlines()):
        if row.get('level')=='error' and row.get('spans'):
            assert row['code']['code']=='unreachable_code',row
            yield (row['message'],tuple(t['text'][0]['text'] for t in row['spans'] if t['is_primary']))
counts=Counter()
for row in map(json.loads,open(sys.argv[1])):
    if "ok" in row["resolved_edits"].values():continue
    counts["strokes"]+=1
    path=tests/row['file']
    source=path.read_bytes().splitlines(True)
    baseline=compile(b''.join(source),True)
    old=list(diagnostics(baseline))
    for line in row['resolved_edits']:
        idx=int(line)
        # The opening of a match is not a statement boundary. These
        # columns have no operation in the scrutinee before its test.
        ahead=row['file']=='box_partial_move_match_892.rs'
        if ahead:
            assert source[idx-1].strip()==b"match *b3 {"
            idx-=1
        data=source.copy()
        place=row['column'].encode()
        code=b'let _ = &('+place+b');\n'
        offset=len(b''.join(data[:idx]))+code.index(place)
        data.insert(idx,code)
        edit=b''.join(data)
        plain=compile(edit,False)
        assert not plain.returncode,plain.stderr
        use,=[s.split()for s in plain.stdout.splitlines() if s.startswith(b'use ')and int(s.split()[1])==offset]
        assert int(use[5])==row['body'] and int(use[6])==row['definition'][0]
        strict=compile(edit,True)
        assert strict.returncode==baseline.returncode and list(diagnostics(strict))==old
        assert all(t==('    values[index(ticket)] = return;',) for msg,t in old)
        print(row['file'],row['mark'],'before match' if ahead else 'after row',line,
              'definition',use[6].decode(), 'unrelated diagnostics',old)
        counts['read before match' if ahead else 'read after row']+=1
print(dict(counts))
