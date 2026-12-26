"""Test the three prohibitions separately. Exercise copying the reference,
a legal method on a shared target and changing a mutable binding as well.
"""

from concurrent.futures import ThreadPoolExecutor
from collections import Counter
from pathlib import Path
import json, os, sys

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def examples():
    for ty, copy, call in [
        ("String", False, "let _=r.len();"),
        ("std::cell::RefCell<String>", False, "r.borrow_mut().clear();"),
        (
            "std::sync::atomic::AtomicUsize",
            False,
            "r.store(0, std::sync::atomic::Ordering::Relaxed);",
        ),
        ("std::rc::Rc<std::cell::RefCell<u32>>", False, "let _=r.borrow_mut();"),
        ("(String,u32)", False, "let _=r.1;"),
        ("[String;2]", False, "let _=r[1].len();"),
        ("Box<dyn Fn(&str) -> bool>", False, 'let _=r("ok");'),
        ("u32", True, "let _=r.count_ones();"),
        ("[u32;2]", True, "let _=r[1];"),
        ("&'a String", True, "let _=r.len();"),
    ]:
        for kind in ("&", "&mut "):
            shared = kind == "&"
            for binding in ("", "mut "):
                tests = [
                    ("unchanged", "", None),
                    ("write target", "*r=v;", "E0594" if shared else None),
                    (
                        "borrow target mutably",
                        "let _=&mut *r;",
                        "E0596" if shared else None,
                    ),
                    ("borrow target", "let _=&*r;", None),
                    (
                        "take target",
                        "let taken=*r; drop(taken);",
                        None if copy else "E0508" if ty.startswith("[") else "E0507",
                    ),
                    ("method or field", call, None),
                    ("change binding", "r=other;", None if binding else "E0384"),
                ]
                if shared:
                    tests.append(
                        ("copy reference", "let again=r; drop((r,again));", None)
                    )
                for tall in [False, True]:
                    sep = "\n" if tall else " "
                    ref = f"&'a {kind[1:]}{ty}"
                    pre = f"fn check<'a>({binding}r:{ref},other:{ref},v:{ty})"
                    for name, use, code in tests:
                        src = pre + "{" + sep + use + sep + "}"
                        yield binding + kind + ty, tall, name, src, use, code


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = list(pool.map(check, examples()))
    (Path(sys.argv[1]) / "reference-probes.json").write_text(
        json.dumps(rows, indent=1) + "\n"
    )
    errors = [r for r in rows if not r["ok"]]
    print(
        len(rows),
        Counter(r["observed"][0][0] if r["observed"] else "ok" for r in rows),
        len(errors),
        "unexpected",
        errors[:1],
    )
    assert not errors
