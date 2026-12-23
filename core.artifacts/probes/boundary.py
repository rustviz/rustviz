"""Small type/permission checks for distinctions the table needs to keep."""
from pathlib import Path
import subprocess, json, os, tempfile
cases = [
    ('field-owner', 'struct S(String); fn f(s: S) { drop(s.0); }', None),
    ('field-drop', 'struct S(String); impl Drop for S { fn drop(&mut self) {} } fn f(s: S) { drop(s.0); }', 'E0509'),
    ('element', 'fn f(v: Vec<String>) { drop(v[0]); }', 'E0507'),
    ('init', 'fn f() { let x: String; x = String::new(); }', None),
    ('reassign', 'fn f() { let x: String; x = String::new(); drop(x); x = String::new(); }', 'E0384'),
    ('reserve-read', 'fn f(mut v: Vec<usize>) { v.push(v.len()); }', None),
    ('reserve-mut', 'fn f(mut v: Vec<usize>) { v.push(v.pop().unwrap()); }', 'E0499'),
    ('active-read', 'fn f(mut v: Vec<usize>) { Vec::push(&mut v, v.len()); }', 'E0502'),
    ('one-of-two', 'fn f(mut x: String) { let a = &x; let b = a; x.clear(); println!("{b}"); }', 'E0502'),
    ('neither', 'fn f(mut x: String) { let a = &x; let b = a; x.clear(); }', None),
    ('through-shared', 'fn f(x: &String) { let a = &*x; let _ = x; println!("{a}"); }', None),
    ('unused-yet-conflicting', 'fn f(mut x: String) { let a = &x; x.clear(); println!("{a}"); }', 'E0502'),
    ('dropped-holder', "struct H<'a>(&'a String); impl Drop for H<'_> { fn drop(&mut self) {} } fn f(mut x: String) { let a = H(&x); x.clear(); }", 'E0502'),
    ('ordinary-holder', "struct H<'a>(&'a String); fn f(mut x: String) { let a = H(&x); x.clear(); }", None),
]
with tempfile.TemporaryDirectory(dir=os.environ.get('TMPDIR')) as out:
    for key, src, expected in cases:
        r = subprocess.run(['rustc','--edition=2024','--crate-type=lib','--emit=metadata','--out-dir',out,
            '--error-format=json','-Awarnings','-'], input=src, capture_output=True, text=True)
        errors=[x['code']['code'] for l in r.stderr.splitlines() if (x:=json.loads(l)).get('level')=='error' and x.get('code')]
        print(key, ' '.join(errors) or 'accepted', src, sep='\t')
        assert (r.returncode == 0 if not expected else r.returncode != 0 and expected in errors), r.stderr
