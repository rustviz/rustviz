"""Emit small enum examples for checking partial moves and replacements."""

from pathlib import Path
import itertools, sys

target = Path(sys.argv[1])
target.mkdir(parents=True, exist_ok=True)
kinds = [
    ("Option<String>", "Some(x)"),
    ("E", "E::Head(x,_)"),
    ("E", "E::Tail(x)"),
    ("E", "E::Head(x,y)"),
    ("Option<E>", "Some(E::Head(x,_))"),
    ("Option<E>", "Some(E::Tail(x))"),
    ("Option<E>", "Some(E::Head(x,y))"),
    ("Result<String,String>", "Ok(x)"),
    ("Result<E,String>", "Ok(E::Head(x,_))"),
]
programs = {}
for capture, k, body in itertools.product(
    ["root", "closure", "struct"], range(len(kinds)), range(9)
):
    ty, pat = kinds[k]
    u = "p.a" if capture == "struct" else "u"
    old = "pre" if capture != "struct" else "p.b"
    head = f"enum E {{ Head(String, String), Tail(String), Blank }}\n"
    if capture == "struct":
        head += f"struct Pair {{ a:{ty}, b:String }}\nfn run(mut p:Pair, v:{ty}, f:bool) {{\n"
    else:
        head += f"fn run(mut u:{ty}, pre:String, v:{ty}, f:bool) {{\n"
    if capture == "closure":
        head += "    let once = || {\n"
    head += f"    drop({old});\n"
    what = [
        f"let {pat} = {u} else {{ if f {{ {u}=v; }} return; }}; drop(x);",
        f"if let {pat} = {u} {{ drop(x); {u}=v; }}",
        f"if f {{ if let {pat} = {u} {{ drop(x); }} {u}=v; }}",
        f"if let {pat} = {u} {{ drop(x); }} if f {{ {u}=v; }}",
        f"if let {pat} = {u} {{ drop(x); if f {{ {u}=v; }} }}",
        f"if let {pat} = {u} {{ drop(x); }} else {{ if f {{ {u}=v; }} }}",
        f"match {u} {{ {pat} if f => {{ drop(x); }}, _=> {{ {u}=v; }} }}",
        f"if f {{ drop({u}); }} if f {{ {u}=v; }}",
        f"let {pat} = {u} else {{ {u}=v; return; }}; drop(x); if f {{ {u}=v; }}",
    ][body]
    tail = "    };\n    once();\n" if capture == "closure" else ""
    code = head + "    " + what + "\n" + tail + "}\n"
    name = f"{capture}_{k}_{body}"
    if body == 7 and code in programs.values():
        continue
    programs[name] = code
    (target / (name + ".rs")).write_text(code)
print("created", len(programs))
