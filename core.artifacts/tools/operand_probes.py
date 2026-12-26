"""Rustc controls for a selected operand, a joined continuation and a guard.

Use the original spelling, then change whitespace only. All inserted
operations are compiler inputs. A refusal counts only when the compiler
diagnoses the intended conflict, on that insertion or the associated use.
"""

from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import os, json, sys, subprocess, tempfile


def controls():
    for connective in ["&&", "||"]:
        src = (
            "fn f(b: bool, x: String) { #a let z=b "
            + connective
            + " { #b drop(x); #c true }; #d }"
        )
        yield "right of " + connective, src, {
            "a": ("let _ = x.len();", None),
            "b": ("let _ = x.len();", None),
            "c": ("let _ = x.len();", "E0382"),
            "d": ("let _ = x.len();", "E0382"),
        }
    yield "binding with guard", (
        "fn g(x: Option<String>) -> usize { match x { Some(mut s) if { #a s.is_empty() } => { #b s.len() }, Some(s) => { #c s.len() }, None => { #d 0 } } }"
    ), {
        "a": ("drop(s);", "E0507"),
        "b": ('s.push_str("!");', None),
        "c": ("let _ = s.len();", None),
        "d": ("drop(x);", None),
    }
    yield "owner after selection", (
        "fn f(x: Option<String>) { match x { Some(s) if { #a s.is_empty() } => { #b drop(s); }, Some(t) => { #c drop(t); }, None => { #d } } #e }"
    ), {
        "a": ("let _ = &x;", None),
        "b": ("let _ = &x;", "E0382"),
        "c": ("let _ = &x;", "E0382"),
        "d": ("let _ = &x;", None),
        "e": ("let _ = &x;", "E0382"),
    }
    yield "move followed by divergence", (
        'fn f(ok: bool, s: String) { if !ok { #a drop(s); #b panic!("rejected"); } #c drop(s); #d }'
    ), {
        "a": ("let _ = &s;", None),
        "b": ("let _ = &s;", "E0382"),
        "c": ("let _ = &s;", None),
        "d": ("let _ = &s;", "E0382"),
    }
    yield "reinitialization", (
        "fn f(b:bool, mut s:String){ drop(s); if b { #a s=String::new(); #b } #c }"
    ), {
        "a": ("let _ = &s;", "E0382"),
        "b": ("let _ = &s;", None),
        "c": ("let _ = &s;", "E0382"),
    }
    yield "right in guard", (
        "fn f(x: Option<String>, b: bool) { match x { Some(s) if b && { #a s.is_empty() } => { #b drop(s); #c }, _ => { #d drop(x); } } }"
    ), {
        "a": ("let _ = &s;", None),
        "b": ("let _ = &s;", None),
        "c": ("let _ = &s;", "E0382"),
        "d": ("let _ = &x;", None),
    }


def inputs():
    for case, src, tests in controls():
        for tall in [False, True]:
            text = (
                src
                if not tall
                else src.replace("{ ", "{\n")
                .replace("; ", ";\n")
                .replace(" }", "\n}")
                .replace(" && ", "\n && ")
                .replace(" || ", "\n || ")
                .replace(" if {", "\n if {")
                .replace(" =>", "\n =>")
            )
            for key, (replacement, expected) in list(tests.items()) + [
                ("unchanged", ("", None))
            ]:
                edited = text
                for hole in tests:
                    edited = edited.replace(
                        "#" + hole, replacement if key == hole else ""
                    )
                assert "#" not in edited
                yield case, tall, key, edited, replacement, expected


def check(job):
    case, tall, point, src, inserted, code = job
    q = subprocess.run(
        [
            "rustc",
            "--edition=2024",
            "--crate-type=lib",
            "--emit=metadata",
            "--error-format=json",
            "-Awarnings",
            "--out-dir",
            tempfile.mkdtemp(prefix="operand-", dir=os.environ.get("TMPDIR")),
            "-",
        ],
        input=src,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=20,
    )
    msgs = [json.loads(x) for x in q.stderr.splitlines()]
    text = src.encode()
    start = text.index(inserted.encode())
    stop = start + len(inserted.encode())
    evidence = []
    for m in msgs:
        if m.get("level") != "error" or not m["spans"]:
            continue
        for span in m["spans"]:
            if not span["is_primary"]:
                continue
            a, b = span["byte_start"], span["byte_end"]
            evidence.append(
                [
                    m["code"]["code"] if m.get("code") else None,
                    m["message"],
                    a,
                    b,
                    text[a:b].decode(),
                ]
            )
    ok = (
        (q.returncode == 0 and not evidence)
        if code == None
        else (
            q.returncode == 1
            and len(evidence) > 0
            and all(
                k == code
                and start <= a < b <= stop
                for k, _, a, b, _ in evidence
            )
        )
    )
    return dict(
        case=case,
        tall=tall,
        point=point,
        source=src,
        inserted=inserted,
        expected=code,
        observed=evidence,
        ok=ok,
    )


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as p:
        answers = list(p.map(check, inputs()))
    failures = [r for r in answers if not r["ok"]]
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    (out / "operand-probes.json").write_text(json.dumps(answers, indent=2) + "\n")
    print(
        len(answers),
        "compiles",
        sum(bool(r["observed"]) for r in answers),
        "refusals",
        len(failures),
        "unanticipated",
        failures[:1],
    )
    assert not failures
