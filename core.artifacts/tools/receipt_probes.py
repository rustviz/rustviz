"""Ask rustc about both inputs of a result and about each supplying arm."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os, sys, json

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def variants():
    # The only difference between the first and second signatures
    # is which argument's lifetime the result needs.
    for name, sig, body, expected in [
        ("either", "'a", "if left.len() > right.len() { left } else { right }", "xy"),
        ("first", "'_", "left", "x"),
        ("literal", "'a", '"ok"', "xy"),
    ]:
        pre = f"fn choose<'a>(left:&'a str,right:&{sig} str)->&'a str {{{body}}}\n"
        for how, expr in [
            ("named", "choose(&x,&y)"),
            ("adjusted", "choose(x.as_str(),y.as_str())"),
            ("field", "Pair { tail:choose(&x,&y) }.tail"),
        ]:
            base = (
                pre
                + "struct Pair<'s>{tail:&'s str}\nfn probe(){let mut x=String::new();let mut y=String::new();"
            )
            base += f"let result={expr}; @ let k=result.len(); # }}"
            for slot in ["x", "y"]:
                for site in ["before", "after", "base"]:
                    inserted = "" if site == "base" else f"{slot}.clear();"
                    code = base.replace(
                        "@", inserted if site == "before" else ""
                    ).replace("#", inserted if site == "after" else "")
                    refused = site == "before" and slot in expected
                    yield f"{name} {how}", False, f"{site} {slot}", code, inserted, (
                        "E0502" if refused else None
                    )

    for layout, expression in [
        ("separate", "Row{name:if flag { %x } else { %y }}"),
        ("whole", "if flag {Row{name:%x}} else {Row{name:%y}}"),
    ]:
        for arm in ["x", "y"]:
            for probed in ["x", "y"]:
                for when in ["none", "arm", "join"]:
                    use = "" if when == "none" else f"let seen=&{probed};"
                    code = (
                        "struct Row{name:String}\nfn probe(x:String,y:String,flag:bool){let row="
                        + expression
                        + "; @ drop(row.name);}"
                    )
                    for slot in ["x", "y"]:
                        exp = f"{{let moved={slot}; {use if when=='arm' and arm==slot else ''} moved}}"
                        code = code.replace("%" + slot, exp)
                    code = code.replace("@", use if when == "join" else "")
                    refused = when == "join" or (when == "arm" and probed == arm)
                    yield f"{layout} {arm}", False, f"{when} {probed}", code, use, (
                        "E0382" if refused else None
                    )


def run(out):
    with ThreadPoolExecutor(max_workers=int(os.environ["STEVEDORE_THREADS"])) as pool:
        records = list(pool.map(check, variants()))
    bad = [r for r in records if not r["ok"]]
    print(
        "receipts",
        len(records),
        sum(bool(r["observed"]) for r in records),
        "refused",
        len(bad),
        "unexpected",
    )
    for r in bad:
        print(r["case"], r["point"], r["expected"], str(r["observed"])[:160])
    out.mkdir(parents=True, exist_ok=True)
    (out / "receipt-probes.json").write_text(
        json.dumps(records, indent=2, sort_keys=True) + "\n"
    )
    assert not bad


if __name__ == "__main__":
    run(Path(sys.argv[1]))
