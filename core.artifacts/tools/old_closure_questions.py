"""Review the *same* 169 disagreements even if the reader changes its sample.

Use the full ID on the old strand, including the body and partition,
to look up the corresponding header on the panel the reader would see.
Keep a missing mark separately, even when the name resolves.
"""

from collections import Counter
from pathlib import Path
from xml.etree import ElementTree
import gzip, html, json, os, sys

src, root, dest, old_root = map(Path, sys.argv[1:])
cases = json.load(gzip.open(src / "environments.json.gz"))
result = []
counts = Counter()
for old in cases:
    q = old["finding"]
    kind = old["category"]
    x = old["name"]
    mid = q["mark"]
    header = "hdr:" + mid.rsplit("@L", 1)[0]
    assert mid.startswith(x + "@")
    page = json.load(gzip.open(root / "pages" / (q["program"] + ".json.gz")))
    panel = ElementTree.fromstring(page["timeline_panel"])

    def words(mark):
        return [
            html.unescape(t.get("data-tooltip-text", ""))
            for t in panel.iter()
            if t.get("data-rv-id") == mark
        ]

    hdr = words(header)
    line = words(mid)
    if kind == "here E0596":
        needed = x + " isn’t mut, so you can’t reassign it or borrow it mutably."
    elif kind == "here E0507":
        needed = x + " can’t be moved out through the closure."
    else:
        assert kind.startswith("capture shared to ")
        needed = None
    same = None
    if not hdr:
        # Do not treat a changed label as a matching test. Check which
        # body and compiler place this ID used to denote, then see what
        # is now said about the identical place.
        def columns(p):
            m = p["checks"]["marks"]
            return {
                key: m["list"][index]["on"]["Column"]
                for key, index in m["elements"]
                if key.startswith("hdr:")
            }

        before = json.load(gzip.open(old_root / "pages" / (q["program"] + ".json.gz")))
        col = columns(before)[header]
        hits = [
            (key, value)
            for key, value in columns(page).items()
            if (value["body"], value["places"]) == (col["body"], col["places"])
        ]
        if len(hits) == 1:
            new, value = hits[0]
            same = dict(old=col, new=value, key=new, words=words(new))
            proj = value["places"][0]["projection"]
            if (
                value["label"]
                in (f"what {x} points to", f"what {x} transitively points to")
                and proj[-1] == "deref"
            ):
                answer = "same place, different subject"
            else:
                answer = "unresolved label change"
        else:
            answer = "lost header"
    elif not line:
        answer = "lost strand"
    elif needed is None:
        answer = "probe changed capture"
    elif all(needed in t for t in hdr):
        answer = "explicit restriction"
        assert not any(needed in t.replace(needed, "") for t in hdr)
    else:
        answer = "unresolved"
    counts[kind + " / " + answer] += 1
    result.append(
        dict(
            program=q["program"],
            line=old["at"],
            op=old["op"],
            binding=x,
            category=kind,
            id=mid,
            header=header,
            new=hdr,
            strand=line,
            needed=needed,
            renamed=same,
            outcome=answer,
        )
    )
print(root.name, "previous reader disagreements", dict(counts), flush=True)
(dest / "earlier-questions.json").write_text(json.dumps(counts, indent=2) + "\n")
(dest / "earlier-questions.json.gz").write_bytes(
    gzip.compress(json.dumps(result, ensure_ascii=False).encode(), mtime=0)
)
