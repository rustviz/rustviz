"""The initializer writes storage before its result binding is in scope."""
import subprocess,json,os
from pathlib import Path
root=Path(os.environ["RUNDIR"])/'big/staged-tests'
root.mkdir(exist_ok=True)
for file,marker,binding,after in [
        ('rustviz-plugin/tests/book/m_04_loop_break_string.rs','break String::from("done");','s','println!'),
        ('scripts/attachment-tests/n1_loop.rs','break 2;','n','println!'),
        ('scripts/attachment-tests/b04.rs','return String::from("none");','out','    out\n')]:
    path=Path(file)
    src=path.read_text()
    use='let _probe = &'+binding+';'
    assert marker in src and after in src
    for before,key in [(True,marker),(False,after)]:
        i=src.index(key) if before else src.rindex(key)
        body=src[:i]+use+'\n'+src[i:]
        out=root/(path.stem+('-before.rs'if before else '-after.rs'))
        out.write_text(body)
        res=subprocess.run(['rustc','--crate-type=lib','--crate-name=test','-Awarnings','--edition=2024',
            '--emit=metadata','--error-format=json',out,'-o',root/'test.rmeta'],capture_output=True)
        out.with_suffix('.jsonl').write_bytes(res.stderr)
        errors=[x['code']['code'] for s in res.stderr.splitlines() if (x:=json.loads(s)).get('code') and
                x['level']=='error' and any(p['is_primary'] and use in body.splitlines()[p['line_start']-1] for p in x['spans'])]
        print(out.name,use,res.returncode,errors)
        assert (res.returncode and errors==["E0425"]) if before else not res.returncode
