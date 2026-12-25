"""Insert a single conflicting use into each reference lifetime.

Compile with the same rustc as the drawing. Compare diagnostics at the
actual inserted range. Include the original program as a control.
"""

from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import os, sys, json

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def cases():
    fixtures = Path("rustviz-plugin/tests")
    for name, tests in [
        (
            "advanced_deref2",
            [
                (3, "x += 10;", None),
                (4, "x += 10;", None),
                (5, "c += 10;", None),
                (6, "c += 10;", "E0503"),
                (7, "c += 10;", "E0503"),
                (8, "c += 10;", "E0503"),
                (9, "c += 10;", None),
            ],
        ),
        (
            "rare/reference_rebindings",
            [
                (3, 'a.push_str("more");', "E0502"),
                (4, 'a.push_str("more");', None),
                (5, 'a.push_str("more");', None),
                (10, 'a.push_str("more");', "E0499"),
                (11, 'a.push_str("more");', None),
                (12, 'a.push_str("more");', None),
                (17, 'a.push_str("more");', "E0499"),
                (18, 'a.push_str("more");', "E0499"),
                (19, 'a.push_str("more");', None),
                (25, 'a.push_str("more");', "E0502"),
                (26, 'a.push_str("more");', None),
                (27, 'a.push_str("more");', None),
                (29, 'a.push_str("more");', "E0502"),
                (30, 'a.push_str("more");', None),
                (33, 'a.push_str("more");', "E0502"),
                (34, 'a.push_str("more");', None),
                (36, 'a.push_str("more");', "E0502"),
                (37, 'a.push_str("more");', None),
                (41, 'a.push_str("more");', "E0502"),
                (42, 'a.push_str("more");', "E0502"),
                (43, 'a.push_str("more");', "E0502"),
                (48, 'a.push_str("more");', None),
                (49, 'a.push_str("more");', None),
                (57, 'a.push_str("more");', "E0502"),
                (58, 'a.push_str("more");', None),
                (59, 'a.push_str("more");', None),
                (66, 'a.push_str("more");', "E0502"),
                (67, 'a.push_str("more");', "E0502"),
                (68, 'a.push_str("more");', "E0502"),
                (71, 'a.push_str("more");', "E0502"),
                (72, 'a.push_str("more");', "E0502"),
                (73, 'a.push_str("more");', None),
                (74, 'a.push_str("more");', None),
            ],
        ),
        (
            "else_if_condition_row_1380",
            [(10, "e += 1;", "E0506"), (11, "e += 1;", None), (14, "e += 1;", None)],
        ),
        (
            "field_until_new_target",
            [
                (23, "let _ = &mut tracks[0];", "E0502"),
                (24, "let _ = &mut tracks[0];", None),
                (26, "let _ = &mut tracks[0];", "E0502"),
            ],
        ),
    ]:
        original = (fixtures / (name + ".rs")).read_text()
        if name == "else_if_condition_row_1380":
            original = original.replace("let e = 0;", "let mut e = 0;", 1)
        if name == "field_until_new_target":
            original = original.replace("let tracks = vec!", "let mut tracks = vec!")
        yield name, True, None, original, "", None
        for line, text, expected in tests:
            lines = original.splitlines(keepends=True)
            assert 0 < line <= len(lines)
            lines.insert(line - 1, "    " + text + "\n")
            yield name, True, line, "".join(lines), text, expected


def run(out):
    with ThreadPoolExecutor(max_workers=int(os.environ["STEVEDORE_THREADS"])) as pool:
        records = list(pool.map(check, cases()))
    bad = [r for r in records if not r["ok"]]
    print(
        "references",
        len(records),
        sum(bool(r["observed"]) for r in records),
        "refused",
        len(bad),
        "unexpected",
    )
    for r in bad:
        print(r["case"], r["point"], r["expected"], str(r["observed"])[:172])
    out.mkdir(parents=True, exist_ok=True)
    (out / "reference-probes.json").write_text(
        json.dumps(records, indent=2, sort_keys=True) + "\n"
    )
    assert not bad


if __name__ == "__main__":
    run(Path(sys.argv[1]))
