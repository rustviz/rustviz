"""Independent capture from the two pointer texts. Inputs are render directories."""
from observe_case import *
from read import files
from rv3_question_paths import inspect
import json

for tag in sys.argv[1:]:
    rb.args.generated = Path(__file__).parent / "question-extra" if tag.startswith("question-") else base/"generated"
    counts=Counter()
    for f in files(tag):
        d=rb.Drawing(base/tag, f)
        inspect(d)
        counts.update(d.stats)
        for item in d.issues:
            print(json.dumps(dict(tag=tag,**item),ensure_ascii=False))
    print(tag, dict(counts), file=sys.stderr)
