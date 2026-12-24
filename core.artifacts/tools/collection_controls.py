"""What can be done with a collection after a move of its lender?

Probe the two sides of the move, with and without the continuation. Keep
the same statements for the control in which no reference enters it.
"""

from pathlib import Path
import json, sys, tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reader_errors as reader

test = Path("rustviz-plugin/tests/learner/iter_held_while_pushing.rs").read_text()
orig = test.splitlines()
shift = orig.index("    let archive = queue;") + 1
out = []


def probe(feature, lines, op, stmt, row, branch, code):
    text = lines[:]
    if branch:
        stmt = "if false { " + stmt + " loop {} }"
    text.insert(row - 1, stmt)
    rc, _, errors = reader.run("\n".join(text), "2021", scratch, "sample")
    q = reader.diagnostic(rc, errors, row)
    record = dict(
        test=feature, row=row, operation=op, statement=stmt, diagnostic=q, errors=errors
    )
    if code:
        assert q == {"where": "across previous conflict", "codes": [code]}, record
        assert any(
            any(i == shift and primary for i, primary, _ in spans)
            and "queue" in message
            for _, message, spans in errors
        ), record
    else:
        assert rc == 0, record
    out.append(record)


with tempfile.TemporaryDirectory() as scratch:
    for feature, lines in (
        ("unchanged", orig),
        (
            "no reference stored",
            [
                x.replace(
                    "let mut done = Vec::new();",
                    "let mut done:Vec<&String> = Vec::new();",
                )
                .replace("done.push(first);", "let _ = first;")
                .replace("done.push(task);", "let _ = task;")
                for x in orig
            ],
        ),
    ):
        probe(feature, lines, "empty", "let _ = ();", shift + 1, False, None)
        for op, stmt in [
            ("length", "let _ = done.len();"),
            ("borrow", "let _ = &done;"),
            ("bind", "let _owner = done;"),
            ("pass", "drop(done);"),
        ]:
            for row in (shift, shift + 1):
                for branch in (False, True):
                    code = "E0505" if feature == "unchanged" and row > shift else None
                    probe(feature, lines, op, stmt, row, branch, code)
print(json.dumps(out, indent=2))
