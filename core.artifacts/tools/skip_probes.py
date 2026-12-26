"""Use the same places with and without a diagram directive."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import sys, os, json

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def trials():
    yield "through a helper", "fn f(s:String){# let pass=s; @\n# let t=pass;# drop(t);#}", {
        "let v=&s;": [None, "E0382", "E0382", "E0382"],
        "let v=&pass;": ["E0425", None, "E0382", "E0382"],
        "let v=&t;": ["E0425", "E0425", None, "E0382"],
    }
    yield "lender", "fn f(mut s:String){let mut opt=s; @\n# let r=&opt;# drop(r);#}", {
        "opt.clear();": [None, "E0502", None],
        "let _v=&opt;": [None, None, None],
        "let _v=&s;": ["E0382"] * 3,
    }
    yield "hidden reference", "fn f(mut s:String){# let r=&mut s; @\n# r.push('a');# let v=&*r;# drop(v);#}", {
        "s.clear();": [None, "E0499", "E0499", "E0499", None],
        "let _q=&s;": [None, "E0502", "E0502", "E0502", None],
        "let _q=&*r;": ["E0425", None, None, None, None],
    }
    yield "closure", "fn f(mut s:String){let mut d=s; @\n# let c=||d.len();# let n=c();#}", {
        "d.clear();": [None, "E0502", None],
        "let _v=d.len();": [None, None, None],
    }
    yield "tuple pattern", "fn f(pair:(String,String)){let (a,b)=pair; @\n# let c=a;# drop(c);#}", {
        "let _z=&pair;": ["E0382"] * 3,
        "let _z=&a;": [None, "E0382", "E0382"],
        "let _z=&b;": [None] * 3,
    }
    yield "destructuring a field", "fn f(mut p:(String,String)){let mut d=p; @\n# let c=||d.0.len();# let n=c();#}", {
        "d.0.clear();": [None, "E0502", None],
        "d.1.clear();": [None, None, None],
    }


def jobs():
    for label, template, expect in trials():
        for use, codes in expect.items():
            assert template.count("#") == len(codes)
            for i, code in enumerate(codes):
                left, *parts = template.split("#")
                src = left + "".join(
                    (use if i == j else "") + s for j, s in enumerate(parts)
                )
                for marked in [False, True]:
                    for tall in [False, True]:
                        code_text = src.replace(
                            "@", "// rustviz: skip" if marked else ""
                        )
                        if tall:
                            code_text = (
                                code_text.replace("{", "{\n    ")
                                .replace("; ", ";\n    ")
                                .replace(";\n    //", "; //")
                                .replace(";let", ";\n    let")
                            )
                        yield label + (
                            " marked" if marked else " plain"
                        ), tall, i, code_text, use, code


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as p:
        results = list(p.map(check, jobs()))
    bad = [x for x in results if not x["ok"]]
    (Path(sys.argv[1]) / "skip-probes.json").write_text(
        json.dumps(results, indent=1) + "\n"
    )
    print(
        len(results),
        "compiles",
        sum(bool(x["observed"]) for x in results),
        "refusals",
        len(bad),
        "unexpected",
        bad[:2],
    )
    assert not bad
