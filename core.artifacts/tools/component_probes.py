"""Have rustc distinguish reusing a call result and reusing the new whole."""

import json, os, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def trials():
    for name, ty, call, copied in [
        ("length", "usize", "s.len()", True),
        ("trim", "&str", "s.trim()", True),
        ("byte", "u8", "s.as_bytes()[0]", True),
        ("text", "String", "s.to_owned()", False),
    ]:
        for kind, body, extra in [
            ("tuple", "(part,other)", True),
            ("array", "[part]", False),
            ("option", "Some(part)", False),
            ("result", "Ok::<_,String>(part)", True),
            ("pair", "Pair(part,other)", True),
            ("nested", "Some((part,other))", True),
        ]:
            for tall in [True, False]:
                separator = "\n" if tall else " "
                for point, line, code in [
                    ("initial", "", None),
                    ("part", "drop(part);", None if copied else "E0382"),
                    (
                        "whole",
                        "drop(whole);",
                        None if copied and not extra else "E0382",
                    ),
                    ("type", f"let _: fn() -> () = {call};", "E0308"),
                ]:
                    source = separator.join(
                        [
                            "struct Pair<T>(T,String);",
                            "fn f(s: &str,other: String) {",
                            f"let part: {ty}={call};",
                            f"let whole={body};",
                            "let consumed=whole;",
                            line,
                            "}",
                        ]
                    )
                    yield name + "/" + kind, tall, point, source, line, code


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        data = list(pool.map(check, trials()))
    (Path(sys.argv[1]) / "component-probes.json").write_text(
        json.dumps(data, indent=1) + "\n"
    )
    errors = [r for r in data if not r["ok"]]
    print(
        "component controls",
        len(data),
        "accepted",
        sum(not r["observed"] for r in data),
        "errors",
        len(errors),
        str(errors[:1])[:300],
    )
    if errors:
        sys.exit(1)
