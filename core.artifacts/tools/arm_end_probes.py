"""Check exactly where a borrowed collection may be modified in a match."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json
import os
import sys

sys.path.insert(0, str(Path(__file__).parent.resolve()))
from operand_probes import check


def cases():
    write = "v.clear();"
    for call in ("v.get(0)", "v.first()", "v.last()", "v.get(i)"):
        for swap in (False, True):
            for block in (False, True):
                for tall in (False, True):
                    arms = ['Some(x) => { @use println!("{}", x); @end }', "None => { @empty }"]
                    if swap:
                        arms.reverse()
                    src = ("fn f(mut v: Vec<i32>, i: usize) { @before "
                           "match " + call + " { " + ", ".join(arms) + " } @after }")
                    if block:
                        src = src.replace('println!("{}", x)', '{ println!("{}", x) }')
                    for cut in ("original", "before", "use", "end", "empty", "after"):
                        edited = src
                        for p in ("before", "use", "end", "empty", "after"):
                            edited = edited.replace("@" + p, write if p == cut else "")
                        if tall:
                            edited = edited.replace("{ ", "{\n").replace("; ", ";\n").replace(" }", "\n}")
                        expected = "E0502" if cut == "use" else None
                        yield call, tall, cut, edited, write if cut != "original" else "", expected


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as workers:
        results = list(workers.map(check, cases()))
    Path(sys.argv[1]).write_text(json.dumps(results, indent=1) + "\n")
    errors = [r for r in results if not r["ok"]]
    print(len(results), "checks,", sum(bool(r["observed"]) for r in results),
          "refusals,", len(errors), "mismatches")
    if errors:
        raise SystemExit(str(errors[0]))
