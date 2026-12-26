"""Check which spelling denotes the moved value at its next use."""

from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from unicodedata import normalize
from itertools import product
import json, os, sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def inputs():
    for name in ["á", "r#Å", "ḉ", "갗", "à"]:
        for forms in product(["NFC", "NFD"], repeat=3):
            a, b, c = [normalize(form, name) for form in forms]
            decl = f"fn f({a}: String) {{"
            for variant, expected, prefix, insertion, suffix in [
                ("moved", "E0382", f"let _taken = {b};", f"let _r = &{c};", ""),
                ("reused", None, f"let _n = {b}.len();", f"drop({c});", ""),
                ("borrowed", "E0505", f"let r = &{b};", f"drop({c});", "drop(r);"),
                ("released", None, f"let r = &{b}; drop(r);", f"drop({c});", ""),
            ]:
                for tall in [True, False]:
                    source = ("\n" if tall else " ").join([decl, prefix, insertion, suffix, "}"])
                    yield [name, *forms], tall, variant, source, insertion, expected


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        answers = list(pool.map(check, inputs()))
    failures = [r for r in answers if not r["ok"]]
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    (out / "unicode-probes.json").write_text(
        json.dumps(answers, indent=1, ensure_ascii=False) + "\n"
    )
    print(len(answers), "compiles", sum(bool(r["observed"]) for r in answers),
          "refusals", len(failures), "unexpected", failures[:1])
    assert not failures
